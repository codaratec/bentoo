// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides phone-width Share popover rig.
//! The original wrapper is pinned; the viewports, same-machine peer and
//! getBoundingClientRect/elementFromPoint probes come from Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-share-pop-phone-browser.mjs";
const PIN: &str = "a221f392db57904b5534c3690fa587644cf7863d1c15228a9d2715bbc5cdb02c";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-title')";
const LONG: &str = "Maximiliana Alexandrovna Featherstonehaugh-Wolfeschlegelsteinhausenberger";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<Vec<u8>> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "slides share-pop-phone original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides",
        ));
    }
    fs::read(shell)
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

fn wait_for(page: &mut Page, expression: &str, seconds: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-share-pop-phone-browser"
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
    let dir: PathBuf =
        std::env::temp_dir().join(format!("bentoo-share-pop-phone-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("sharepop-{}.bento.html", std::process::id()));
    fs::write(&file, &shell)?;
    let url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid temp deck path"))?
        .to_string();

    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut blocked_sockets = 0usize;
    for width in [390, 320] {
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
            json!({"width":width,"height":760,"deviceScaleFactor":1,"mobile":true}),
        )?;
        page.command(
            "Emulation.setTouchEmulationEnabled",
            json!({"enabled":true,"maxTouchPoints":1}),
        )?;
        page.command("Emulation.setLocaleOverride", json!({"locale":"en-US"}))?;
        page.command("Page.navigate", json!({"url":url}))?;
        page.wait(BOOT)?;
        let info = page.evaluate(
            "(()=>({room:window.bento.doc.collab?.room,docId:window.bento.doc.docId}))()",
        )?;
        let doc_id = info["docId"].as_str().unwrap_or("");

        // Open Share from wherever the bar put it (inside ⋯ at phone width).
        let folded = page.evaluate(
            "(()=>{const btn=document.querySelector('.ed-btn-share');const own=btn.closest('.ed-dropdown');for(let a=own?.parentElement;a;a=a.parentElement){if(a.classList?.contains('ed-dropdown')&&!a.classList.contains('open'))a.firstElementChild.click()}if(!own.classList.contains('open'))btn.click();return !!own.parentElement.closest('.ed-dropdown')})()",
        )? == true;
        check(
            &mut results,
            folded,
            format!("{width}px: Share is folded into ⋯ (the case under test)"),
        );
        page.evaluate(
            "(()=>{[...document.querySelectorAll('.ed-share-pop button')].find((b)=>/Go live/.test(b.getAttribute('aria-label')||b.textContent))?.click();return true})()",
        )?;
        thread::sleep(Duration::from_millis(500));

        if page.evaluate(&format!(
            "(()=>{{const ch=new BroadcastChannel(`bento-sync-{doc}`);ch.onmessage=(e)=>{{if(e.data?.pv===undefined||window.__sent)return;window.__sent=true;ch.postMessage({{pv:e.data.pv,t:'p',a:'rig-long',p:{{name:{name},color:'#8FA3BF',slide:window.bento.doc.slides[0].id,sel:[],role:'editor'}}}})}};return true}})()",
            doc = json!(doc_id).as_str().unwrap_or(""),
            name = json!(LONG)
        ))? != true {
            return Err(invalid("could not plant the long-name collaborator"));
        }
        if !wait_for(
            &mut page,
            "document.querySelectorAll('.ed-share-peers .ed-share-peer').length >= 1",
            10,
        )? {
            return Err(invalid("the long-name collaborator never appeared"));
        }
        if !wait_for(&mut page, "!document.querySelector('.ed-toast.show')", 15)? {
            return Err(invalid("the joined toast never cleared"));
        }
        thread::sleep(Duration::from_millis(400));
        let m = page.evaluate(
            r##"(()=>{
                const pop=[...document.querySelectorAll('.ed-share-pop')].find((x)=>x.closest('.ed-dropdown.open'));
                const r=pop.getBoundingClientRect();
                const who=pop.querySelector('.ed-share-peers .ed-share-peer .who');
                const actions=[...pop.querySelectorAll('.ed-share-btn')].filter((b)=>b.offsetParent);
                const hits=actions.map((b)=>{
                    b.scrollIntoView({block:'nearest'});
                    const br=b.getBoundingClientRect();
                    const x=br.left+Math.min(br.width/2,40),y=br.top+br.height/2;
                    const inView=br.left>=0&&br.right<=innerWidth&&br.width>0;
                    const top=document.elementFromPoint(x,y);
                    return {label:(b.getAttribute('aria-label')||b.textContent).trim().slice(0,30),inView,hit:!!top&&(top===b||b.contains(top))};
                });
                return {
                    vw:innerWidth,left:r.left,right:r.right,width:r.width,
                    inMore:(()=>{const more=pop.parentElement.closest('.ed-menu');if(!more)return null;const mr=more.getBoundingClientRect();return getComputedStyle(pop).position==='static'&&r.left>=mr.left-0.5&&r.right<=mr.right+0.5})(),
                    nameCut:who?who.scrollWidth>who.clientWidth:null,
                    whoRight:who?who.getBoundingClientRect().right:null,
                    hits
                };
            })()"##,
        )?;
        let vw = m["vw"].as_f64().unwrap_or(0.0);
        let left = m["left"].as_f64().unwrap_or(0.0);
        let right = m["right"].as_f64().unwrap_or(0.0);
        let pop_width = m["width"].as_f64().unwrap_or(0.0);
        let who_right = m["whoRight"].as_f64().unwrap_or(0.0);
        let bad = m["hits"]
            .as_array()
            .map(|hits| {
                hits.iter()
                    .filter(|h| h["inView"] != true || h["hit"] != true)
                    .map(|h| h["label"].as_str().unwrap_or("?"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            left >= 0.0 && right <= vw,
            format!(
                "{width}px: the Share popover is inside the viewport ({}..{} of {})",
                left.round(),
                right.round(),
                vw
            ),
        );
        check(
            &mut results,
            pop_width <= vw - 16.0 + 0.5,
            format!(
                "{width}px: and at most the viewport less 16px wide ({}px)",
                pop_width.round()
            ),
        );
        check(
            &mut results,
            m["inMore"] == true,
            format!(
                "{width}px: the popover opens as a section of the ⋯ list, not floating beside it"
            ),
        );
        check(
            &mut results,
            m["nameCut"] == true && who_right <= vw,
            format!("{width}px: the long name is cut by its own ellipsis, on screen"),
        );
        let hits = m["hits"].as_array().map_or(0, Vec::len);
        check(
            &mut results,
            hits > 0 && bad.is_empty(),
            format!(
                "{width}px: every share action is on screen and takes the tap ({})",
                if bad.is_empty() {
                    "all".to_string()
                } else {
                    bad
                }
            ),
        );
        let errs = exceptions(&mut page);
        check(
            &mut results,
            errs.is_empty(),
            format!(
                "{width}px: no page errors{}",
                if errs.is_empty() {
                    String::new()
                } else {
                    format!(": {}", errs[0])
                }
            ),
        );
        blocked_sockets += page
            .evaluate("(window.__nativeBlockedWebSockets||[]).length")?
            .as_u64()
            .unwrap_or(0) as usize;
        page.command("Page.close", json!({}))?;
    }
    println!("  (WebSockets blocked by the native offline check: {blocked_sockets})");
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-share-pop-phone-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    } else {
        println!("\n{passed}/{total} checks");
    }
    if passed != total {
        let failed = total - passed;
        return Err(invalid(format!("{failed} checks failed")));
    }
    Ok(())
}
