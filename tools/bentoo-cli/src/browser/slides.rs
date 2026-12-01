// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Actual slides editor/history, saved-file and Reveal navigation regression.
//! Input goes through trusted CDP mouse/keyboard events; there is no JS host.
use super::{invalid, Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;
use std::{fs, io, path::Path};

fn require(condition: bool, message: &str) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn click(page: &mut Page, selector: &str) -> io::Result<()> {
    let point = page.evaluate(&format!("(()=>{{const e={selector};if(!e)throw Error('Missing slides control');e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();if(!r.width||!r.height)throw Error('Hidden slides control');return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"))?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point["x"],"y":point["y"],"button":"left","clickCount":1}),
        )?;
    }
    Ok(())
}
fn key(page: &mut Page, key: &str, code: &str, number: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        page.command("Input.dispatchKeyEvent", json!({"type":kind,"key":key,"code":code,"windowsVirtualKeyCode":number,"nativeVirtualKeyCode":number,"modifiers":if kind=="keyUp" {0} else {modifiers}}))?;
    }
    Ok(())
}
fn reload(page: &mut Page) -> io::Result<()> {
    page.evaluate("window.__nativeSlidesOldContext=true")?;
    page.command("Page.reload", json!({"ignoreCache":true}))?;
    page.wait("!window.__nativeSlidesOldContext && !!window.bentoo?.doc && !document.getElementById('bento-splash')")
}
fn screenshot(root: &Path, page: &mut Page, name: &str) -> io::Result<()> {
    let shot = page.command("Page.captureScreenshot", json!({"format":"png"}))?;
    let data = STANDARD
        .decode(
            shot["data"]
                .as_str()
                .ok_or_else(|| invalid("slides screenshot has no data"))?,
        )
        .map_err(invalid)?;
    let directory = root.join("tools/bentoo-cli/.cache/screenshots");
    fs::create_dir_all(&directory)?;
    fs::write(directory.join(name), data)
}

pub fn check(root: &Path, page: &mut Page, browser: &Browser) -> io::Result<()> {
    page.command(
        "Network.setBlockedURLs",
        json!({"urls":["http://*","https://*","ws://*","wss://*"]}),
    )?;
    let opened = page.evaluate("({id:window.bentoo.doc.docId,title:window.bentoo.doc.title,locale:window.bentoo.i18n.locale(),alias:window.bentoo===window.bento,backend:window.bentoo.runtime.document.backend})")?;
    require(
        opened["locale"] == "en" && opened["alias"] == true && opened["backend"] == "rust-wasm",
        "slides initial locale, compatible alias or actual document-history backend changed",
    )?;
    let id = opened["id"]
        .as_str()
        .ok_or_else(|| invalid("slides document has no identity"))?;
    require(
        page.evaluate("document.title.includes('bentoo/slides')")? == true,
        "slides tab title lost app branding",
    )?;
    let modifier = if page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform)")? == true {
        4
    } else {
        2
    };
    click(page, "document.querySelector('.ed-title')")?;
    key(page, "a", "KeyA", 65, modifier)?;
    page.command("Input.insertText", json!({"text":"Rust 🦀 中文"}))?;
    key(page, "Tab", "Tab", 9, 0)?;
    page.wait("window.bentoo.doc.title==='Rust 🦀 中文'")?;
    click(page, "document.querySelector('.ed-topbar [data-cmd=undo]')")?;
    page.wait(&format!("window.bentoo.doc.title==={}", opened["title"]))?;
    key(page, "z", "KeyZ", 90, modifier | 8)?;
    page.wait("window.bentoo.doc.title==='Rust 🦀 中文'")?;

    // The public JSON-import path owns validation/default expansion and must
    // retain the already-open identity. Two slides plus a reveal step exercise
    // Reveal's transformed class/state code and actual GSAP morph navigation.
    let imported = page.evaluate(r#"(()=>{
      const doc=window.bentoo.read();doc.title='Imported 😀';doc.compact=true;
      doc.present={...doc.present,morphSeconds:0.12,slideNumber:true};
      doc.slides=[
        {id:'native-slide-one',transition:'fade',elements:[
          {type:'text',id:'native-shared-title',x:96,y:80,w:1088,h:90,html:'Native slide one',fontSize:44},
          {type:'text',id:'native-step',x:96,y:210,w:1088,h:80,html:'Revealed by keyboard',fontSize:28,fx:{step:1}}
        ]},
        {id:'native-slide-two',transition:'morph',elements:[
          {type:'text',id:'native-shared-title',x:240,y:120,w:800,h:100,html:'Native slide two',fontSize:44}
        ]}
      ];
      const result=window.bentoo.loadDoc(JSON.stringify(doc));
      return {ok:!!result,id:window.bentoo.doc.docId,title:window.bentoo.doc.title,dropped:result?.dropped??[]};
    })()"#)?;
    require(
        imported == json!({"ok":true,"id":id,"title":"Imported 😀","dropped":[]}),
        &format!("slides JSON import failed or changed identity: {imported}"),
    )?;
    page.wait("document.querySelector('.ed-title')?.value==='Imported 😀'")?;

    click(
        page,
        "document.querySelector('.ed-present-pill .ed-pill-caret')",
    )?;
    click(page, "[...document.querySelectorAll('.ed-present-pill .ed-menu button')].find(b=>b.textContent.trim()==='Present in this tab')")?;
    let ready = "!!document.querySelector('.bento-present-overlay .reveal.ready .slides > section.present [data-el-id=\"native-step\"].bento-step-hidden')";
    if let Err(error) = page.wait(ready) {
        let state = page.evaluate("({overlay:!!document.querySelector('.bento-present-overlay'),revealClass:document.querySelector('.bento-present-overlay .reveal')?.className,sections:[...document.querySelectorAll('.bento-present-overlay .slides>section')].map(s=>({class:s.className,display:getComputedStyle(s).display,width:s.getBoundingClientRect().width,height:s.getBoundingClientRect().height}))})");
        return Err(invalid(format!(
            "slides presentation did not initialize: {error}; DOM {state:?}; exceptions {:?}",
            page.exceptions
        )));
    }
    let first = page.evaluate("(()=>{const r=document.querySelector('.bento-present-overlay .reveal');const sections=[...r.querySelectorAll('.slides>section')];const active=r.querySelector('.slides>section.present');const box=active.getBoundingClientRect();return {count:sections.length,index:sections.indexOf(active),wide:box.width>500,tall:box.height>300,text:active.textContent.includes('Native slide one')}})()")?;
    require(
        first == json!({"count":2,"index":0,"wide":true,"tall":true,"text":true}),
        &format!("Reveal did not render a real first slide: {first}"),
    )?;
    key(page, "ArrowRight", "ArrowRight", 39, 0)?;
    page.wait("(()=>{const s=document.querySelector('.bento-present-overlay .slides>section.present');return s?.textContent.includes('Native slide one')&&!s.querySelector('[data-el-id=\"native-step\"]').classList.contains('bento-step-hidden')})()")?;
    key(page, "ArrowRight", "ArrowRight", 39, 0)?;
    page.wait("document.querySelector('.bento-present-overlay .slides>section.present')?.textContent.includes('Native slide two')===true")?;
    page.evaluate(
        "new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))",
    )?;
    screenshot(root, page, "slides-presentation.png")?;
    key(page, "ArrowLeft", "ArrowLeft", 37, 0)?;
    page.wait("(()=>{const s=document.querySelector('.bento-present-overlay .slides>section.present');return s?.textContent.includes('Native slide one')&&!s.querySelector('[data-el-id=\"native-step\"]').classList.contains('bento-step-hidden')})()")?;
    key(page, "ArrowLeft", "ArrowLeft", 37, 0)?;
    page.wait("document.querySelector('.bento-present-overlay .slides>section.present [data-el-id=\"native-step\"]')?.classList.contains('bento-step-hidden')===true")?;
    key(page, "Escape", "Escape", 27, 0)?;
    page.wait("!document.querySelector('.bento-present-overlay')&&document.querySelector('.ed-title')?.value==='Imported 😀'")?;

    let serialized = page.evaluate("window.bentoo.serialize()")?;
    let html = serialized
        .as_str()
        .ok_or_else(|| invalid("slides serialize did not return HTML"))?;
    require(
        html.matches("id=\"bento-doc\"").count() == 1
            && ["bento/deflate-b86", "bento/lzma-b91", "bento/deflate-b64"]
                .iter()
                .any(|codec| html.contains(codec)),
        "slides save lost its plaintext document or compressed embedded runtime",
    )?;
    let path = root.join("tools/bentoo-cli/.cache/slides-ui/saved.bento.html");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, html)?;
    require(
        fs::read_to_string(&path)? == html,
        "saved slides bytes changed on disk",
    )?;

    let mut reopened = browser.page()?;
    let result = reopened_check(root, &mut reopened, &path, id);
    // A shared profile exercises persisted preferences, but other apps still
    // need an English first run. Restore and remove the explicit preference
    // on both file URLs even if a regression fails midway through the test.
    let cleanup = reopened.evaluate("Promise.resolve(window.bentoo?.i18n?.setLocale('en')).then(()=>{localStorage.removeItem('bento-lang');return true})");
    let original_cleanup = page.evaluate("Promise.resolve(window.bentoo.i18n.setLocale('en')).then(()=>{localStorage.removeItem('bento-lang');return true})");
    let close = reopened.command("Page.close", json!({}));
    result?;
    cleanup?;
    original_cleanup?;
    close?;
    require(
        page.exceptions.is_empty() && page.wasm_requests.is_empty(),
        &format!(
            "slides editor errors {:?}, remote WASM {:?}",
            page.exceptions, page.wasm_requests
        ),
    )?;
    println!("bentoo/slides: trusted title edit/undo/redo, JSON import, Reveal steps/morph next/prev/exit, offline save/reopen and persisted Chinese passed");
    Ok(())
}

fn reopened_check(root: &Path, page: &mut Page, path: &Path, id: &str) -> io::Result<()> {
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Network.setBlockedURLs",
        json!({"urls":["http://*","https://*","ws://*","wss://*"]}),
    )?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
    page.command("Page.addScriptToEvaluateOnNewDocument", json!({"source":"Object.defineProperty(navigator,'language',{get:()=> 'zh-CN'});Object.defineProperty(navigator,'languages',{get:()=> ['zh-CN','zh']});"}))?;
    let path = path.canonicalize()?;
    let url = reqwest::Url::from_file_path(path)
        .map_err(|_| invalid("cannot form saved slides file URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bentoo?.doc && !document.getElementById('bento-splash')")?;
    let state = page.evaluate("({id:window.bentoo.doc.docId,title:window.bentoo.doc.title,backend:window.bentoo.runtime.document.backend,locale:window.bentoo.i18n.locale(),slides:window.bentoo.doc.slides.length})")?;
    require(
        state
            == json!({"id":id,"title":"Imported 😀","backend":"rust-wasm","locale":"en","slides":2}),
        &format!("saved slides did not reopen independently offline: {state}"),
    )?;
    page.evaluate("Promise.resolve(window.bentoo.i18n.setLocale('zh-Hans')).then(()=>true)")?;
    reload(page)?;
    page.wait("window.bentoo.i18n.locale()==='zh-Hans'&&window.bentoo.i18n.t('Save')==='保存'&&[...document.querySelectorAll('[title],[aria-label]')].some(e=>(e.title+' '+e.getAttribute('aria-label')).includes('保存'))")?;
    screenshot(root, page, "slides-language.png")?;
    page.evaluate("Promise.resolve(window.bentoo.i18n.setLocale('en')).then(()=>{localStorage.removeItem('bento-lang');return true})")?;
    reload(page)?;
    require(
        page.evaluate(
            "window.bentoo.i18n.locale()==='en'&&localStorage.getItem('bento-lang')===null",
        )? == true,
        "slides preference cleanup did not restore English default",
    )?;
    require(
        page.exceptions.is_empty() && page.wasm_requests.is_empty(),
        &format!(
            "saved slides errors {:?}, remote WASM {:?}",
            page.exceptions, page.wasm_requests
        ),
    )?;
    Ok(())
}
