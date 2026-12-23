// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides image-style rig.
//! The original wrapper is pinned; each picture `fit`/`radius` value is drawn
//! in a real show and checked against injected style and egress over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-image-style-browser.mjs";
const PIN: &str = "a3b8a2367e112ebcebf6ec0c32b266240a148a45ac9b48ff8ded0846815f38aa";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "document.querySelectorAll('.reveal [data-el-id=\"i1\"] img').length>0";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const DECK: &str = "https://deck.test/";
const O: &str = "https://h.t";
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
fn rows() -> Vec<(&'static str, Value, &'static str, &'static str)> {
    vec![
        (
            "fit cover, radius 12",
            json!({"fit":"cover","radius":12}),
            "cover",
            "12px",
        ),
        (
            "fit contain, no radius",
            json!({"fit":"contain"}),
            "contain",
            "0px",
        ),
        ("no fit at all", json!({}), "fill", "0px"),
        (
            "a fit followed by another declaration",
            json!({"fit":format!("cover;background:url({O}/fit.png)")}),
            "fill",
            "0px",
        ),
        (
            "a radius followed by another declaration",
            json!({"radius":format!("1;background:url({O}/radius.png);x:")}),
            "fill",
            "0px",
        ),
    ]
}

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
        return Err(invalid("slides image-style original source changed; review its complete body before updating the pin"));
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

fn open_case(browser: &Browser, dir: &Path, index: usize, extra: &Value) -> io::Result<Page> {
    let shell_html = fs::read_to_string(dir.join("shell.html"))?;
    let at = shell_html
        .find(OPEN)
        .ok_or_else(|| invalid("no #bento-doc in shell"))?
        + OPEN.len();
    let end = shell_html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("no closing bento-doc script tag"))?
        + at;
    let mut element = json!({"id":"i1","type":"image","x":100,"y":100,"w":300,"h":200,"rotation":0,"opacity":1,"src":PNG});
    if let (Some(map), Some(ext)) = (element.as_object_mut(), extra.as_object()) {
        for (k, v) in ext {
            map.insert(k.clone(), v.clone());
        }
    }
    let doc = json!({
        "format":"bento/slides","version":1,"title":"img","docId":"rig-image-style","readonly":true,
        "size":{"width":1280,"height":720},
        "theme":{"background":"#ffffff","color":"#111111","accent":"#ff9e8a","fontFamily":"sans-serif"},
        "slides":[{"id":"s1","background":"#ffffff","elements":[element]}]
    });
    let spliced = format!(
        "{}\n{}\n{}{}",
        &shell_html[..at],
        doc.to_string().replace('<', "\\u003c"),
        CLOSE,
        &shell_html[end + CLOSE.len()..]
    );
    let name = format!("row-{index}.html");
    let url = format!("{DECK}{name}");
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-offline','on')}catch{};return true})()"}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_mock_routes(vec![
        (url.clone(), 200, "text/html".into(), spliced.into_bytes()),
        (format!("{O}/"), 200, "image/png".into(), Vec::new()),
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    Ok(page)
}

pub fn handles(command: &str) -> bool {
    command == "test-image-style-browser"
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
        std::env::temp_dir().join(format!("bentoo-image-style-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::copy(root.join(SHELL), dir.join("shell.html"))?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();

    for (index, (what, extra, want_fit, want_radius)) in rows().iter().enumerate() {
        let mut page = open_case(&browser, &dir, index, extra)?;
        thread::sleep(Duration::from_millis(500));
        let got = page.evaluate("(()=>{const img=document.querySelector('.reveal [data-el-id=\"i1\"] img');const cs=getComputedStyle(img);return {fit:cs.objectFit,radius:cs.borderTopLeftRadius,bg:img.style.backgroundImage}})()")?;
        page.evaluate(&format!(
            "(async()=>{{try{{await fetch('{O}/control.png')}}catch{{}}return true}})()"
        ))?;
        thread::sleep(Duration::from_millis(400));
        let egress = page.take_mock_log();
        page.command("Page.close", json!({}))?;

        check(
            &mut results,
            got["fit"] == *want_fit,
            format!("{what}: object-fit is {want_fit} ({})", got["fit"]),
        );
        check(
            &mut results,
            got["radius"] == *want_radius,
            format!(
                "{what}: the corner radius is {want_radius} ({})",
                got["radius"]
            ),
        );
        check(
            &mut results,
            got["bg"].as_str().unwrap_or("").is_empty(),
            format!("{what}: the picture's style holds no background"),
        );
        check(
            &mut results,
            egress.iter().any(|u| u.contains("control.png")),
            format!("{what}: the recorder sees a page-made load (control)"),
        );
        check(
            &mut results,
            !egress
                .iter()
                .any(|u| !u.contains("control.png") && u.contains("h.t")),
            format!("{what}: nothing else was fetched"),
        );
    }

    let _ = fs::remove_dir_all(&dir);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-image-style-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
