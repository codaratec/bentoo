// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides code-typewriter browser rig.
//! The original wrapper is pinned; the spliced deck, manual animation clock
//! and token visibility readings come from Rust/CDP without a JS host.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-typewriter-browser.mjs";
const PIN: &str = "5e8f1f2cc01ddf4b53765cd4e46b7d22cf9111cb58304706485a73c86bafea1c";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const INIT: &str = "(()=>{try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-reduce-motion','off')}catch{};return true})()";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-sidebar .ed-thumb')";
const A: &str = "let total = price * count";
const B: &str = "let total = price * count\nconst label = format(total)";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "slides typewriter original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    fs::read_to_string(&shell)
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

fn key(page: &mut Page, name: &str, code: &str, vk: u32, text: Option<&str>) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":0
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

fn tick(page: &mut Page, secs: f64) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{let left={secs};while(left>1e-9){{const d=Math.min(0.05,left);window.bento.anim.tick(d);left-=d}}return true}})()"
    ))?;
    Ok(())
}

fn syms(page: &mut Page, index: usize) -> io::Result<(Vec<String>, i64)> {
    let value = page.evaluate(&format!(
        "(async()=>{{document.querySelectorAll('.ed-sidebar .ed-thumb')[{}].click();await new Promise((r)=>setTimeout(r,300));const host=document.querySelector('.ed-stage-scale .bento-el-code');return {{ids:[...host.querySelectorAll('[data-sym]')].map((s)=>s.dataset.sym),empty:[...host.querySelectorAll('[data-sym]')].filter((s)=>!s.textContent).length}}}})()",
        index
    ))?;
    let ids = value["ids"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    Ok((ids, value["empty"].as_i64().unwrap_or(-1)))
}

fn read(page: &mut Page, id: &str, carried: &[String]) -> io::Result<Value> {
    page.evaluate(&format!(
        r##"(()=>{{
            const id={id},carriedIds={carried};
            const host=[...document.querySelectorAll(`.bento-present-overlay [data-el-id="${{id}}"]`)].find((n)=>n.closest('section.present'))
                ?? document.querySelector(`.bento-present-overlay [data-el-id="${{id}}"]`);
            const shown=(s)=>{{
                const cs=getComputedStyle(s);
                if(Number(cs.opacity)<0.99)return 0;
                const m=/inset\(\S+ ([\d.]+)%/.exec(cs.clipPath);
                return m?1-Number(m[1])/100:1;
            }};
            const ink=[...host.querySelectorAll('[data-sym]')].filter((s)=>/\S/.test(s.textContent));
            const frac=(list)=>{{const n=list.reduce((a,s)=>a+s.textContent.length,0);return n?list.reduce((a,s)=>a+shown(s)*s.textContent.length,0)/n:1}};
            return {{
                all:frac(ink),
                carried:frac(ink.filter((s)=>carriedIds.includes(s.dataset.sym))),
                fresh:frac(ink.filter((s)=>!carriedIds.includes(s.dataset.sym))),
                partial:ink.some((s)=>{{const v=shown(s);return v>0&&v<1}}),
                cursors:host.querySelectorAll('.bento-code-cursor, .cursor').length
            }};
        }})()"##,
        id = json!(id),
        carried = json!(carried)
    ))
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-typewriter-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let shell = approve(root)?;
    let long = (0..60)
        .map(|i| {
            format!(
                "const value{i} = compute({i}, value{})",
                if i > 0 { i - 1 } else { 0 }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let code = |id: &str, content: &str, fx: bool| {
        let mut e = json!({
            "id":id,"type":"code","x":100,"y":100,"w":1000,"h":500,"fontSize":20,
            "fontFamily":"ui-monospace, monospace","align":"left","valign":"top",
            "lineHeight":1.4,"color":"#1E2A3A","content":content
        });
        if fx {
            e["fx"] = json!({"typeWriter":true});
        }
        e
    };
    let doc = json!({
        "format":"bento/slides","version":1,"docId":"typewriter-rig","title":"typewriter",
        "size":{"width":1280,"height":720},
        "theme":{"background":"#ffffff","color":"#1E2A3A","accent":"#f7a600","fontFamily":"system-ui"},
        "present":{"typeWriterSeconds":0.08},
        "slides":[
            {"id":"s1","background":"#ffffff","transition":"none","notes":"",
             "elements":[{"id":"title","type":"text","x":100,"y":100,"w":800,"h":120,"html":"<p>start</p>"}]},
            {"id":"s2","background":"#ffffff","transition":"none","notes":"","elements":[code("cd", A, false)]},
            {"id":"s3","background":"#ffffff","transition":"morph","notes":"","elements":[code("cd", B, true)]},
            {"id":"s4","background":"#ffffff","transition":"none","notes":"","elements":[code("mid", B, true)]},
            {"id":"s5","background":"#ffffff","transition":"none","notes":"","elements":[code("long", &long, true)]},
            {"id":"s6","background":"#ffffff","transition":"none","notes":"",
             "elements":[{"id":"end","type":"text","x":100,"y":100,"w":800,"h":120,"html":"<p>end</p>"}]}
        ]
    });
    let at = shell
        .find(OPEN)
        .ok_or_else(|| invalid("packaged shell has no #bento-doc block"))?
        + OPEN.len();
    let close_at = shell[at..]
        .find(CLOSE)
        .map(|position| at + position)
        .ok_or_else(|| invalid("packaged shell has no closing #bento-doc boundary"))?;
    let file = std::env::temp_dir().join(format!(
        "bentoo-typewriter-{}.bento.html",
        std::process::id()
    ));
    fs::write(
        &file,
        format!(
            "{}{}{}",
            &shell[..at],
            serde_json::to_string(&doc)
                .map_err(invalid)?
                .replace('<', "\\u003c"),
            &shell[close_at..]
        ),
    )?;
    let deck_url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid spliced deck path"))?
        .to_string();

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":deck_url}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(800));
    page.take_events();

    println!("the format\n");
    let kept = page.evaluate(
        "({fx:window.bento.doc.slides[2].elements[0].fx?.typeWriter,secs:window.bento.doc.present?.typeWriterSeconds})",
    )?;
    check(
        &mut results,
        kept["fx"] == true && kept["secs"] == 0.08,
        format!(
            "fx.typeWriter and present.typeWriterSeconds survive opening the file (got {}, {})",
            kept["fx"], kept["secs"]
        ),
    );

    println!("\nthe editor\n");
    let (plain, _plain_empty) = syms(&mut page, 1)?;
    let (typed, typed_empty) = syms(&mut page, 2)?;
    let carried_count = plain.iter().filter(|id| typed.contains(id)).count();
    check(
        &mut results,
        !plain.is_empty() && carried_count == plain.len(),
        format!("every token of the plain slide keeps its id on the typewriter slide ({carried_count}/{})", plain.len()),
    );
    check(
        &mut results,
        typed_empty == 0,
        format!("no empty token spans ({typed_empty})"),
    );
    let cursors =
        page.evaluate("document.querySelectorAll('.bento-code-cursor, .ed-root .cursor').length")?;
    check(
        &mut results,
        cursors == 0,
        format!("no cursor anywhere in the editor — canvas or thumbnails ({cursors})"),
    );

    println!("\nthe show\n");
    page.evaluate(
        "(()=>{document.querySelectorAll('.ed-sidebar .ed-thumb')[0].click();window.bento.anim.setManual(true);return true})()",
    )?;
    thread::sleep(Duration::from_millis(200));
    key(&mut page, "F5", "F5", 116, None)?;
    page.wait("!!document.querySelector('.bento-present-overlay .reveal .slides > section')")?;
    thread::sleep(Duration::from_millis(500));
    let next = |page: &mut Page| -> io::Result<()> {
        key(page, "ArrowRight", "ArrowRight", 39, None)?;
        thread::sleep(Duration::from_millis(150));
        Ok(())
    };
    let prev = |page: &mut Page| -> io::Result<()> {
        key(page, "ArrowLeft", "ArrowLeft", 37, None)?;
        thread::sleep(Duration::from_millis(150));
        Ok(())
    };

    next(&mut page)?; // s2
    tick(&mut page, 1.5)?;
    next(&mut page)?; // s3
    tick(&mut page, 0.35)?;
    let m1 = read(&mut page, "cd", &plain)?;
    tick(&mut page, 0.6)?;
    let m2 = read(&mut page, "cd", &plain)?;
    check(
        &mut results,
        m1["carried"] == 1 && m2["carried"] == 1,
        format!(
            "on the morph arrival the carried tokens are shown at once ({}, {})",
            m1["carried"], m2["carried"]
        ),
    );
    let f1 = m1["fresh"].as_f64().unwrap_or(0.0);
    let f2 = m2["fresh"].as_f64().unwrap_or(0.0);
    check(
        &mut results,
        f1 < f2 && f2 < 1.0,
        format!("only the new text types in, and it advances ({f1:.2} → {f2:.2})"),
    );
    check(
        &mut results,
        m1["partial"] == true || m2["partial"] == true || (f2 > f1 && f2 - f1 < 0.6),
        "it types a character at a time, not a token at a time",
    );
    check(
        &mut results,
        m2["cursors"] == 1,
        format!("one cursor while typing ({})", m2["cursors"]),
    );
    tick(&mut page, 5.0)?;
    let m3 = read(&mut page, "cd", &plain)?;
    check(
        &mut results,
        m3["all"] == 1 && m3["cursors"] == 0,
        format!(
            "the run ends whole, cursor gone (shown {}, cursors {})",
            m3["all"], m3["cursors"]
        ),
    );

    next(&mut page)?; // s4
    tick(&mut page, 0.8)?;
    let r1 = read(&mut page, "mid", &[])?;
    key(&mut page, "m", "KeyM", 77, Some("m"))?;
    thread::sleep(Duration::from_millis(150));
    let r2 = read(&mut page, "mid", &[])?;
    tick(&mut page, 2.0)?;
    let r3 = read(&mut page, "mid", &[])?;
    check(
        &mut results,
        r1["all"].as_f64().unwrap_or(1.0) < 1.0,
        format!("s4 is mid-run before M ({})", r1["all"]),
    );
    check(
        &mut results,
        r2["all"] == 1 && r2["cursors"] == 0 && r3["all"] == 1 && r3["cursors"] == 0,
        format!(
            "M settles at once — all shown, no cursor — and nothing resumes ({}/{}, then {}/{})",
            r2["all"], r2["cursors"], r3["all"], r3["cursors"]
        ),
    );
    key(&mut page, "m", "KeyM", 77, Some("m"))?;
    thread::sleep(Duration::from_millis(150));
    tick(&mut page, 8.0)?;

    next(&mut page)?; // s5
    let chars = long.chars().count();
    tick(&mut page, 0.5)?;
    let l0 = read(&mut page, "long", &[])?;
    tick(&mut page, 7.5)?;
    let l1 = read(&mut page, "long", &[])?;
    check(
        &mut results,
        l0["all"].as_f64().unwrap_or(1.0) < 1.0 && l1["all"] == 1 && l1["cursors"] == 0,
        format!(
            "{chars} characters finish inside the cap — done 8 s in ({} → {}, cursors {})",
            l0["all"], l1["all"], l1["cursors"]
        ),
    );

    prev(&mut page)?; // s4
    tick(&mut page, 0.6)?;
    let e0 = read(&mut page, "mid", &[])?;
    next(&mut page)?;
    tick(&mut page, 0.2)?;
    let e1 = read(&mut page, "mid", &[])?;
    check(
        &mut results,
        e0["all"].as_f64().unwrap_or(1.0) < 1.0 && e1["all"] == 1 && e1["cursors"] == 0,
        format!(
            "leaving a slide mid-run leaves it whole ({} → {}, cursors {})",
            e0["all"], e1["all"], e1["cursors"]
        ),
    );
    let errs = exceptions(&mut page);
    check(
        &mut results,
        errs.is_empty(),
        format!(
            "no page error{}",
            if errs.is_empty() {
                String::new()
            } else {
                format!(" — {}", errs[0])
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-typewriter-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks passed");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
