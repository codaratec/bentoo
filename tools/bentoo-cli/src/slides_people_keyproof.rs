// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides people-panel key-proof rig.
//! The original wrapper is pinned; the same-machine BroadcastChannel presence
//! frames and DOM reads come from Rust/CDP with no Playwright or JS host.
use crate::browser::{Browser, Page};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-people-keyproof-browser.mjs";
const PIN: &str = "c3cd0ddeed6c7c43d1e05f736ba366ae21c8f526bc9c717844bc6238d96414e9";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-title')";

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
            "slides people-keyproof original source changed; review its complete body before updating the pin",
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

fn panel_open(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate("!!document.querySelector('.ed-dropdown.open .ed-share-pop')")? == true)
}

fn toggle(page: &mut Page) -> io::Result<()> {
    page.evaluate("(()=>{document.querySelector('.ed-btn-share')?.click();return true})()")?;
    Ok(())
}

fn ensure_open(page: &mut Page) -> io::Result<()> {
    if !panel_open(page)? {
        toggle(page)?;
    }
    Ok(())
}

fn close_panel(page: &mut Page) -> io::Result<()> {
    if panel_open(page)? {
        toggle(page)?;
    }
    Ok(())
}

fn rows(page: &mut Page) -> io::Result<Vec<(String, String, bool, String)>> {
    let value = page.evaluate(
        "(()=>[...document.querySelectorAll('.ed-share-peers .ed-share-peer')].map((r)=>({name:r.querySelector('.who')?.textContent||'',who:r.querySelector('.who')?.title||'',kick:!!r.querySelector('.kick'),hint:r.querySelector('.kick-unproven')?.title||''})))()",
    )?;
    Ok(value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    (
                        item["name"].as_str().unwrap_or("").to_string(),
                        item["who"].as_str().unwrap_or("").to_string(),
                        item["kick"].as_bool().unwrap_or(false),
                        item["hint"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-people-keyproof-browser"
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
        std::env::temp_dir().join(format!("bentoo-people-keyproof-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("people-{}.bento.html", std::process::id()));
    fs::write(&file, &shell)?;
    let url = reqwest::Url::from_file_path(&file)
        .map_err(|_| invalid("invalid temp deck path"))?
        .to_string();

    let browser = Browser::launch()?;
    let mut results = Vec::new();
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
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    let info = page.evaluate("(()=>{const c=window.bento.doc.collab;return {v:c?.v,hasPriv:!!c?.ownerPriv,room:c?.room,docId:window.bento.doc.docId}})()")?;
    check(
        &mut results,
        info["v"] == 2 && info["hasPriv"] == true,
        "the fresh deck is a v2 owner copy",
    );

    ensure_open(&mut page)?;
    page.evaluate(
        "(()=>{const b=[...document.querySelectorAll('.ed-share-pop button')].find((x)=>/Go live/.test(x.getAttribute('aria-label')||x.textContent));if(b)b.click();return true})()",
    )?;
    thread::sleep(Duration::from_millis(500));
    close_panel(&mut page)?;

    // A raw sender on the document's channel; the wire version comes from a
    // frame the editor sent.
    if page.evaluate(&format!(
        "(()=>{{const d={};const b64u=(u8)=>btoa(String.fromCharCode(...u8)).replace(/\\+/g,'-').replace(/\\//g,'_').replace(/=+$/,'');const ch=new BroadcastChannel(`bento-sync-${{d.docId}}`);const roomId=d.room.split('/').pop();ch.onmessage=(e)=>{{if(e.data?.pv!==undefined)window.__pv=e.data.pv}};window.__peer={{async key(){{const kp=await crypto.subtle.generateKey({{name:'ECDSA',namedCurve:'P-256'}},true,['sign','verify']);return {{key:kp.privateKey,pub:b64u(new Uint8Array(await crypto.subtle.exportKey('raw',kp.publicKey)))}}}},async beat(actor,name,pub,signWith){{const f={{pv:window.__pv,t:'p',a:actor,p:{{name,color:'#8FA3BF',slide:window.bento.doc.slides[0].id,sel:[],pub,role:'editor'}}}};if(signWith){{const t=Date.now();const text=`pres.v1.${{roomId}}.${{actor}}.${{pub}}.${{t}}`;const sig=new Uint8Array(await crypto.subtle.sign({{name:'ECDSA',hash:'SHA-256'}},signWith,new TextEncoder().encode(text)));f.kp={{t,g:b64u(sig)}}}}ch.postMessage(f)}}}};return true}})()",
        json!(info)
    ))? != true {
        return Err(invalid("could not plant the same-machine presence peer"));
    }
    if !wait_for(&mut page, "window.__pv !== undefined", 8)? {
        return Err(invalid(
            "the editor never published a wire version on the channel",
        ));
    }

    if page.evaluate("(async()=>{window.__k=await window.__peer.key();return true})()")? != true {
        return Err(invalid("could not generate the test identity key"));
    }
    let kpub = page.evaluate("window.__k.pub")?;
    if page.evaluate(&format!(
        "(async()=>{{await window.__peer.beat('rig-proven','Proven',{},window.__k.key);await window.__peer.beat('rig-unproven','Unproven',{},null);return true}})()",
        json!(kpub),
        json!(kpub)
    ))? != true {
        return Err(invalid("could not send the presence beats"));
    }
    thread::sleep(Duration::from_millis(600));
    ensure_open(&mut page)?;
    if !wait_for(
        &mut page,
        "document.querySelectorAll('.ed-share-peers .ed-share-peer').length >= 2",
        5,
    )? {
        return Err(invalid("the people panel did not list both peers"));
    }
    let r = rows(&mut page)?;
    let pro = r.iter().find(|x| x.0.starts_with("Proven"));
    let unp = r.iter().find(|x| x.0.starts_with("Unproven"));
    check(
        &mut results,
        pro.is_some() && unp.is_some(),
        "both rows are listed",
    );
    check(
        &mut results,
        pro.is_some_and(|x| x.1.starts_with("Key-verified identity")),
        "control: the peer that proved its key reads \"Key-verified identity\"",
    );
    check(
        &mut results,
        pro.is_some_and(|x| x.2),
        "control: the proven peer offers a remove control",
    );
    check(
        &mut results,
        unp.is_some_and(|x| {
            x.1.starts_with("Claimed key") && !x.1.to_lowercase().contains("verified")
        }),
        "the unproven row reads \"Claimed key\", never \"verified\"",
    );
    check(
        &mut results,
        unp.is_some_and(|x| !x.2),
        "the unproven row offers no remove control",
    );
    check(
        &mut results,
        unp.is_some_and(|x| x.3.contains("Reset access")),
        "the unproven row points at \"Reset access…\"",
    );

    // Legacy room: no v:2 -> no key wording, no per-key remove.
    close_panel(&mut page)?;
    page.evaluate("(()=>{window.bento.doc.collab.v=undefined;return true})()")?;
    if page.evaluate(&format!(
        "(async()=>{{await window.__peer.beat('rig-proven','Proven',{},window.__k.key);return true}})()",
        json!(kpub)
    ))? != true {
        return Err(invalid("could not send the legacy-room beat"));
    }
    thread::sleep(Duration::from_millis(400));
    ensure_open(&mut page)?;
    let r = rows(&mut page)?;
    check(
        &mut results,
        !r.is_empty()
            && r.iter()
                .all(|x| !x.2 && x.3.is_empty() && !x.1.to_lowercase().contains("key")),
        "legacy room: no identity wording and no per-key remove",
    );
    let errs = exceptions(&mut page);
    check(
        &mut results,
        errs.is_empty(),
        format!("no page errors {}", errs.join("|")),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-people-keyproof-browser","passed":passed,"checks":total,"failures":total-passed})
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
