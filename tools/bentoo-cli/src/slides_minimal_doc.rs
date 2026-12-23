// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides minimal-doc browser rig.
//! The original wrapper is pinned; every document block is spliced and booted
//! in real Chrome by Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::Browser;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-minimal-doc-browser.mjs";
const PIN: &str = "37740a86c3012bc18e9fb8da55d8793aa9342d634688e417863923fe843245b3";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar') && !document.getElementById('bento-splash')";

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

fn approve(root: &Path) -> io::Result<(String, String, String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides minimal-doc original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_bytes = fs::read(&shell)?;
    let shell_hash = format!("{:x}", Sha256::digest(&shell_bytes));
    let html =
        String::from_utf8(shell_bytes).map_err(|_| invalid("packaged shell is not UTF-8"))?;
    let at = html
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell carries no #bento-doc opening tag"))?
        + OPEN.len();
    let end = html[at..]
        .find(CLOSE)
        .ok_or_else(|| invalid("packaged shell carries no #bento-doc closing tag"))?
        + at;
    Ok((
        shell.to_string_lossy().into_owned(),
        shell_hash,
        html[..at].to_string(),
        html[end..].to_string(),
    ))
}

struct Boot {
    booted: bool,
    errors: Vec<String>,
    doc: Option<Value>,
}

fn boot(
    browser: &Browser,
    dir: &Path,
    counter: usize,
    prefix: &str,
    suffix: &str,
    doc: Option<&Value>,
) -> io::Result<Boot> {
    let file = dir.join(format!("d{counter}.bento.html"));
    let payload = doc
        .map(|value| {
            serde_json::to_string(value)
                .map_err(invalid)
                .map(|json| json.replace('<', "\\u003c"))
        })
        .transpose()?
        .unwrap_or_default();
    fs::write(&file, format!("{prefix}{payload}{suffix}"))?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid temporary document path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    let until = Instant::now() + Duration::from_secs(8);
    let mut booted = false;
    loop {
        if page.evaluate(BOOT)? == true {
            booted = true;
            break;
        }
        if Instant::now() >= until {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let doc = if booted {
        Some(page.evaluate("JSON.parse(JSON.stringify(window.bento.doc))")?)
    } else {
        None
    };
    let errors: Vec<String> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    page.command("Page.close", json!({}))?;
    Ok(Boot {
        booted,
        errors,
        doc,
    })
}

fn cases() -> Vec<(&'static str, Option<Value>)> {
    let slide = |elements: Value| json!({"format":"bento/slides","slides":[{"id":"s1","elements":elements}]});
    vec![
        (
            "no theme, no size (the report)",
            Some(
                json!({"format":"bento/slides","title":"plain","slides":[{"id":"s1","elements":[]}]}),
            ),
        ),
        (
            "no title, slide with only an id",
            Some(json!({"format":"bento/slides","slides":[{"id":"s1"}]})),
        ),
        (
            "partial theme, no size",
            Some(
                json!({"format":"bento/slides","title":"p","theme":{"accent":"#ff0000"},"slides":[{"id":"s1","background":"#123456","elements":[]}]}),
            ),
        ),
        ("null element", Some(slide(json!([null])))),
        ("number element", Some(slide(json!([3])))),
        ("element with no type", Some(slide(json!([{}])))),
        (
            "text with no html",
            Some(slide(
                json!([{"type":"text","id":"t","x":0,"y":0,"w":100,"h":40}]),
            )),
        ),
        ("shape with no kind", Some(slide(json!([{"type":"shape"}])))),
        ("image with no src", Some(slide(json!([{"type":"image"}])))),
        ("table with no rows", Some(slide(json!([{"type":"table"}])))),
        ("media with no src", Some(slide(json!([{"type":"media"}])))),
        (
            "junk slides",
            Some(
                json!({"format":"bento/slides","slides":[7,null,{"id":"s2","elements":[null,3,{}]}]}),
            ),
        ),
    ]
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn future_doc() -> Value {
    json!({
        "format":"bento/slides","title":"from a newer Bento","futureDocKey":{"a":1},
        "theme":{"background":"#fff","color":"#111","accent":"#f60","fontFamily":"serif","futureThemeKey":"x"},
        "size":{"width":1280,"height":720},
        "slides":[{"id":"s1","background":"#fff","transition":"fade","notes":"","futureSlideKey":"y",
            "elements":[{"type":"hologram","id":"h","x":0,"y":0,"w":50,"h":50,"beam":3},
                        {"type":"text","id":"t","x":0,"y":0,"w":100,"h":40,"html":"hi","futureProp":true}]}]
    })
}

fn scenarios(
    browser: &Browser,
    dir: &Path,
    prefix: &str,
    suffix: &str,
) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();
    let mut counter = 0usize;
    let mut next = |browser: &Browser, doc: Option<&Value>| -> io::Result<Boot> {
        counter += 1;
        boot(browser, dir, counter, prefix, suffix, doc)
    };

    println!("under-specified documents boot\n");
    for (name, doc) in cases() {
        let r = next(browser, doc.as_ref())?;
        let detail = r
            .errors
            .first()
            .map(|e| e.chars().take(80).collect::<String>());
        check(
            &mut results,
            r.booted && r.errors.is_empty(),
            match detail {
                Some(first) => format!("{name} — {first}"),
                None => name.to_string(),
            },
        );
    }

    println!("\nwhat was given is kept\n");
    {
        let r = next(browser, cases()[2].1.as_ref())?;
        let d = r.doc.as_ref();
        check(
            &mut results,
            d.and_then(|d| d["title"].as_str()) == Some("p")
                && d.and_then(|d| d["theme"]["accent"].as_str()) == Some("#ff0000"),
            format!(
                "title and the given accent survive ({}, {})",
                d.and_then(|d| d["title"].as_str()).unwrap_or("none"),
                d.and_then(|d| d["theme"]["accent"].as_str())
                    .unwrap_or("none")
            ),
        );
        check(
            &mut results,
            d.and_then(|d| d["slides"][0]["background"].as_str()) == Some("#123456"),
            "the slide's own background survives",
        );
        check(
            &mut results,
            d.and_then(|d| d["theme"]["fontFamily"].as_str()).is_some()
                && d.and_then(|d| d["size"]["width"].as_f64()).unwrap_or(0.0) > 0.0,
            "the missing theme keys and size are filled",
        );
    }

    println!("\nformat additivity: what this version does not know survives\n");
    {
        let future = future_doc();
        let r = next(browser, Some(&future))?;
        check(
            &mut results,
            r.booted && r.errors.is_empty(),
            "a document from a newer version boots",
        );
        let d = r.doc.as_ref();
        check(
            &mut results,
            d.and_then(|d| d["futureDocKey"]["a"].as_i64()) == Some(1)
                && d.and_then(|d| d["theme"]["futureThemeKey"].as_str()) == Some("x")
                && d.and_then(|d| d["slides"][0]["futureSlideKey"].as_str()) == Some("y"),
            "unknown document, theme and slide keys are kept",
        );
        let els = d.and_then(|d| d["slides"][0]["elements"].as_array());
        check(
            &mut results,
            els.is_some_and(|els| {
                els.iter()
                    .any(|e| e["type"] == "hologram" && e["beam"] == 3)
            }),
            "an element of an unknown type is kept, whole",
        );
        check(
            &mut results,
            els.is_some_and(|els| {
                els.iter()
                    .any(|e| e["type"] == "text" && e["futureProp"] == true)
            }),
            "an unknown property on a known element is kept",
        );
    }

    println!("\ncontrol\n");
    {
        let r = next(browser, None)?;
        let count = r
            .doc
            .as_ref()
            .and_then(|d| d["slides"].as_array())
            .map(|s| s.len())
            .unwrap_or(0);
        check(
            &mut results,
            r.booted && r.errors.is_empty() && count > 10,
            format!("the starter deck boots ({count} slides)"),
        );
    }
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-minimal-doc-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash, prefix, suffix) = approve(root)?;
    let dir = std::env::temp_dir().join(format!("bento-minimal-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let outcome = (|| -> io::Result<Vec<(bool, String)>> {
        let browser = Browser::launch()?;
        scenarios(&browser, &dir, &prefix, &suffix)
    })();
    let _ = fs::remove_dir_all(&dir);
    let results = outcome?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-minimal-doc-browser",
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
            "{failed} slides minimal-doc browser checks failed"
        )));
    }
    println!("slides minimal documents: defaults, element drops and format additivity");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_minimal_doc_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-minimal-doc-browser"));
        assert!(!handles("test-slides-shift-select-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(cases().len(), 12);
        assert_eq!(CLOSE, concat!("</scr", "ipt>"));
    }
}
