// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides top-bar information-architecture rig.
//! The original wrapper is pinned; menu maps, preferences persistence, ⌘K
//! discovery and multi-locale/width fit are checked over Rust/CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-menus-ia-browser.mjs";
const PIN: &str = "43badc29ab7e5842e0a85907f2e4fc99af572a68afa297a7c5683d50390ede42";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar')";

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
        return Err(invalid(
            "slides menus-ia original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides")
    })?;
    let _ =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(())
}

type Results = RefCell<Vec<(bool, String)>>;

fn check(results: &Results, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.borrow_mut().push((condition, message));
}

fn section<F>(results: &Results, act: F)
where
    F: FnOnce() -> io::Result<()>,
{
    if let Err(error) = act() {
        check(
            results,
            false,
            format!(
                "threw: {}",
                error.to_string().split('\n').next().unwrap_or("")
            ),
        );
    }
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn point(page: &mut Page, selector: &str) -> io::Result<Option<(f64, f64)>> {
    let v = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    Ok(match (v["x"].as_f64(), v["y"].as_f64()) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    })
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let Some((x, y)) = point(page, selector)? else {
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            page,
            kind,
            x,
            y,
            if kind == "mousePressed" { 1 } else { 0 },
            0,
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    for kind in ["rawKeyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "rawKeyDown" { modifiers } else { 0 }
        });
        if kind == "rawKeyDown" {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        let (name, code, vk, modifiers) = match ch {
            'a'..='z' => (
                ch.to_string(),
                format!("Key{}", ch.to_ascii_uppercase()),
                u32::from(ch) - 32,
                0,
            ),
            'A'..='Z' => (ch.to_string(), format!("Key{ch}"), u32::from(ch), 8),
            ' ' => (" ".into(), "Space".into(), 32, 0),
            other => return Err(invalid(format!("unsupported rig character: {other:?}"))),
        };
        key(page, &name, &code, vk, modifiers, Some(&ch.to_string()))?;
    }
    Ok(())
}

fn open(
    browser: &Browser,
    shell: &str,
    width: u32,
    height: u32,
    lang: Option<&str>,
) -> io::Result<Page> {
    let source = match lang {
        Some(l) => format!(
            "(()=>{{try{{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-lang',{})}}catch{{}};return true}})()",
            json!(l)
        ),
        None => "(()=>{try{localStorage.setItem('bento-slideshow-started','1')}catch{};return true})()".into(),
    };
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":source}),
    )?;
    page.set_accept_dialogs(false);
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command("Page.navigate", json!({"url":shell}))?;
    page.wait(BOOT)?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn rows(page: &mut Page, selector: &str) -> io::Result<Vec<String>> {
    let expr = format!(
        "(()=>[...document.querySelectorAll({})].map((b)=>b.getAttribute('aria-label')??b.querySelector('.ed-menu-label')?.textContent?.trim()??b.textContent.trim()))()",
        json!(format!("{selector} > .ed-btn"))
    );
    Ok(page
        .evaluate(&expr)?
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default())
}

fn fit(page: &mut Page, selector: &str) -> io::Result<Value> {
    let expr = format!(
        r#"(()=>{{const m=document.querySelector({s});const rows=[...m.querySelectorAll(':scope > .ed-btn')];return {{
            rows:rows.length,
            noIcon:rows.filter((b)=>!(b.querySelector('svg')?.getBoundingClientRect().width>0)).length,
            cut:rows.filter((b)=>b.scrollWidth>b.clientWidth+0.5).length,
            xScroll:m.scrollWidth>m.clientWidth+0.5,yScroll:m.scrollHeight>m.clientHeight+0.5,
            sameLine:rows.every((b)=>{{const i=b.querySelector('svg')?.getBoundingClientRect(),l=b.querySelector('span')?.getBoundingClientRect();return !i||!l||Math.abs((i.top+i.bottom)/2-(l.top+l.bottom)/2)<4}}),
            caps:(()=>{{const groups=[];let g=[];for(const ch of m.children){{if(ch.classList.contains('ed-menu-sep')){{groups.push(g);g=[]}}else g.push(ch)}}groups.push(g);const withCap=groups.filter((x)=>x[0]?.classList.contains('ed-menu-cap')).length;return withCap===0||withCap===groups.length}})()
        }}}})()"#,
        s = json!(selector)
    );
    page.evaluate(&expr)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-menus-ia-browser"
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
    let shell_url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let results = RefCell::new(Vec::new());
    let mut page = open(&browser, &shell_url, 1440, 900, None)?;

    section(&results, || {
        click_selector(&mut page, ".ed-split-caret")?;
        let save = rows(&mut page, ".ed-save-menu")?;
        check(
            &results,
            save.len() == 3
                && save[0].to_lowercase().contains("copy")
                && save[1].to_lowercase().contains("new deck")
                && save[2].to_lowercase().contains("password"),
            format!("exactly the ways to save ({})", save.join(" · ")),
        );
        check(
            &results,
            !save.iter().any(|x| {
                ["JSON", "PowerPoint", "images", "history", "scratch"]
                    .iter()
                    .any(|w| x.to_lowercase().contains(&w.to_lowercase()))
            }),
            "nothing that is not saving",
        );
        click_selector(&mut page, ".ed-split-caret")?;
        Ok(())
    });

    section(&results, || {
        click_selector(&mut page, ".ed-logo")?;
        let cmds = page.evaluate(
            "[...document.querySelectorAll('.ed-file-menu > .ed-btn')].map((b)=>b.dataset.cmd)",
        )?;
        let want = [
            "start-scratch",
            "import-pptx",
            "export-pdf",
            "export-images",
            "export-pptx",
            "version-history",
            "doc-props",
            "compress-images",
            "copy-json",
            "copy-compact-json",
            "replace-json",
            "about",
        ];
        let have: Vec<String> = cmds
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &results,
            want.iter().all(|c| have.iter().any(|x| x == c)),
            format!("every document command is there ({})", have.join(", ")),
        );
        let caps = page.evaluate("[...document.querySelectorAll('.ed-file-menu > .ed-menu-cap')].map((c)=>c.textContent)")?;
        let cap_list: Vec<String> = caps
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        check(
            &results,
            cap_list.iter().any(|c| c.contains("Export"))
                && cap_list.iter().any(|c| c.contains("Advanced")),
            format!("grouped under captions ({})", cap_list.join(", ")),
        );
        let pf = page.evaluate("document.querySelector('.ed-file-menu [data-cmd=\"export-pdf\"]')?.querySelector('.ed-menu-keys')?.textContent??''")?;
        check(
            &results,
            pf.as_str().unwrap_or("").contains('P'),
            "Print shows its shortcut there",
        );
        click_selector(&mut page, ".ed-file-menu [data-cmd=\"doc-props\"]")?;
        thread::sleep(Duration::from_millis(200));
        let props = page
            .evaluate("document.querySelector('.ed-about')?.innerText??''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            &results,
            props.contains("Author") && props.contains("Keywords") && props.contains("{{author}}"),
            "Document properties opens its own dialog with the fields",
        );
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
        click_selector(&mut page, ".ed-logo")?;
        click_selector(&mut page, ".ed-file-menu [data-cmd=\"version-history\"]")?;
        let until = Instant::now() + Duration::from_secs(3);
        let mut opened = false;
        while Instant::now() < until {
            if page.evaluate("!!document.querySelector('.ed-version-box')")? == true {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        check(&results, opened, "Version history opens");
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
        page.evaluate("document.querySelectorAll('.ed-about-overlay, .ed-dialog-overlay').forEach((o)=>o.remove());true")?;
        Ok(())
    });

    section(&results, || {
        let pdf = page.evaluate("(()=>{const e=document.querySelector('.ed-topbar .ed-group-right > [data-cmd=\"export-pdf\"]');return e?{visible:!!e.offsetParent,title:e.title??''}:null})()")?;
        check(
            &results,
            pdf["visible"] == true,
            "Print is a visible bar button",
        );
        let title = pdf["title"].as_str().unwrap_or("");
        check(
            &results,
            title.contains("⌘P") || title.contains("Ctrl+P") || title.contains("CtrlP"),
            format!("its hint carries ⌘P ({title})"),
        );
        Ok(())
    });

    section(&results, || {
        let app = page.evaluate("[...document.querySelectorAll('.ed-topbar .ed-app > button, .ed-topbar .ed-app > .ed-dropdown > button')].map((b)=>({cmd:b.dataset.cmd??'',name:b.getAttribute('aria-label')??b.title,title:b.title,w:Math.round(b.getBoundingClientRect().width)}))")?;
        let arr = app.as_array().cloned().unwrap_or_default();
        check(
            &results,
            arr.len() == 3,
            format!(
                "one group of three ({})",
                arr.iter()
                    .map(|a| a["name"].as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(" · ")
            ),
        );
        let has_help = arr
            .iter()
            .any(|a| a["cmd"] == "help" && a["title"].as_str().unwrap_or("").contains('?'));
        let has_prefs = arr
            .iter()
            .any(|a| a["cmd"] == "preferences" && a["title"].as_str().unwrap_or("").contains(','));
        check(
            &results,
            has_help && has_prefs,
            "shortcuts (?) and preferences (⌘,) carry their keys",
        );
        let widths: Vec<i64> = arr.iter().filter_map(|a| a["w"].as_i64()).collect();
        check(
            &results,
            widths.iter().all(|w| *w == widths[0]),
            format!(
                "same-size buttons ({})",
                widths
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join("/")
            ),
        );
        check(
            &results,
            page.evaluate("!document.querySelector('.ed-topbar .ed-lang-menu')")? == true,
            "no loose language button on the bar",
        );
        key(&mut page, ",", "Comma", 188, 2, Some(","))?;
        thread::sleep(Duration::from_millis(200));
        let prefs = page.evaluate("(()=>{const e=document.querySelector('.ed-about');return e?{text:e.innerText,cls:e.className}:{text:'',cls:''}})()")?;
        let ptext = prefs["text"].as_str().unwrap_or("");
        check(
            &results,
            prefs["cls"].as_str().unwrap_or("").contains("ed-prefs"),
            "⌘, opens Preferences",
        );
        check(
            &results,
            [
                "Appearance",
                "Language",
                "automatically",
                "Shrink photos",
                "Offline",
            ]
            .iter()
            .all(|w| ptext.contains(w)),
            "Preferences holds the app's settings",
        );
        check(
            &results,
            !["Author", "Keywords", "Compress pictures"]
                .iter()
                .any(|w| ptext.contains(w)),
            "…and nothing of the document",
        );
        let was = page
            .evaluate("document.querySelector('.ed-prefs input[type=checkbox]').checked")?
            == true;
        click_selector(&mut page, ".ed-prefs input[type=checkbox]")?;
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
        click_selector(&mut page, ".ed-topbar [data-cmd=\"preferences\"]")?;
        thread::sleep(Duration::from_millis(150));
        check(
            &results,
            (page.evaluate("document.querySelector('.ed-prefs input[type=checkbox]').checked")?
                == true)
                == !was,
            "a setting persists across reopening",
        );
        click_selector(&mut page, ".ed-prefs input[type=checkbox]")?;
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
        Ok(())
    });

    section(&results, || {
        click_selector(&mut page, ".ed-logo")?;
        click_selector(&mut page, ".ed-file-menu [data-cmd=\"about\"]")?;
        thread::sleep(Duration::from_millis(200));
        let about = page
            .evaluate("document.querySelector('.ed-about')?.innerText??''")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let re = regex::Regex::new(r"v\d+\.\d+\.\d+").unwrap();
        check(
            &results,
            re.is_match(&about) && about.contains("Check for updates"),
            "version and the update check",
        );
        check(
            &results,
            ![
                "Appearance",
                "Offline",
                "Shrink photos",
                "Author",
                "Keywords",
                "Compress pictures",
            ]
            .iter()
            .any(|w| about.contains(w)),
            "no settings and no document properties",
        );
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
        Ok(())
    });

    section(&results, || {
        for q in [
            "Preferences",
            "Document properties",
            "Version history",
            "Print",
            "Replace from JSON",
            "Language",
            "Keyboard shortcuts",
        ] {
            key(&mut page, "k", "KeyK", 75, 2, None)?;
            thread::sleep(Duration::from_millis(150));
            type_text(&mut page, q)?;
            thread::sleep(Duration::from_millis(150));
            let hit = page.evaluate("[...document.querySelectorAll('.ed-cmdk-list [role=option], .ed-cmdk-list li, .ed-cmdk-row')].map((x)=>x.textContent).join(' | ')")?
                .as_str().unwrap_or("").to_lowercase();
            let first = q.split(' ').next().unwrap_or("").to_lowercase();
            check(
                &results,
                hit.contains(&first),
                format!("⌘K \"{q}\" finds it"),
            );
            key(&mut page, "Escape", "Escape", 27, 0, None)?;
        }
        Ok(())
    });
    let errors = exceptions(&mut page);
    check(
        &results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            errors.first().map(|e| format!(": {e}")).unwrap_or_default()
        ),
    );
    page.command("Page.close", json!({}))?;

    for (w, h) in [(1440, 900), (1280, 800)] {
        for lang in ["en", "pt", "de"] {
            section(&results, || {
                let mut q = open(&browser, &shell_url, w, h, Some(lang))?;
                let tag = format!("{lang} {w}×{h}");
                click_selector(&mut q, ".ed-logo")?;
                let file = fit(&mut q, ".ed-file-menu")?;
                check(
                    &results,
                    file["noIcon"] == 0,
                    format!(
                        "{tag}: every File row has an icon ({}) without",
                        file["noIcon"]
                    ),
                );
                check(
                    &results,
                    file["caps"] == true,
                    format!("{tag}: File captions are all-or-none"),
                );
                check(
                    &results,
                    file["cut"] == 0 && file["xScroll"] == false && file["yScroll"] == false,
                    format!(
                        "{tag}: File fits — no cut row, no scrollbar (cut {}, x {}, y {})",
                        file["cut"], file["xScroll"], file["yScroll"]
                    ),
                );
                key(&mut q, "Escape", "Escape", 27, 0, None)?;
                mouse(
                    &mut q,
                    "mousePressed",
                    w as f64 / 2.0,
                    h as f64 - 40.0,
                    1,
                    0,
                )?;
                mouse(
                    &mut q,
                    "mouseReleased",
                    w as f64 / 2.0,
                    h as f64 - 40.0,
                    0,
                    0,
                )?;
                click_selector(&mut q, ".ed-split-caret")?;
                let save = fit(&mut q, ".ed-save-menu")?;
                check(
                    &results,
                    save["cut"] == 0
                        && save["xScroll"] == false
                        && save["yScroll"] == false
                        && save["noIcon"] == 0,
                    format!("{tag}: Save fits with its icons"),
                );
                click_selector(&mut q, ".ed-split-caret")?;
                click_selector(&mut q, ".ed-app > .ed-dropdown > .ed-btn")?;
                let help = fit(&mut q, ".ed-help-menu")?;
                check(
                    &results,
                    help["sameLine"] == true
                        && help["noIcon"] == 0
                        && help["cut"] == 0
                        && help["xScroll"] == false,
                    format!("{tag}: Help rows are icon and label on one line, none cut"),
                );
                mouse(
                    &mut q,
                    "mousePressed",
                    w as f64 / 2.0,
                    h as f64 - 40.0,
                    1,
                    0,
                )?;
                mouse(
                    &mut q,
                    "mouseReleased",
                    w as f64 / 2.0,
                    h as f64 - 40.0,
                    0,
                    0,
                )?;
                click_selector(&mut q, ".ed-topbar [data-cmd=\"preferences\"]")?;
                let pw = q
                    .evaluate(
                        "document.querySelector('.ed-prefs')?.getBoundingClientRect().width??0",
                    )?
                    .as_f64()
                    .unwrap_or(0.0);
                check(&results, pw >= 520.0, format!("{tag}: Preferences is wide enough for label and control on one line ({}px)", pw.round()));
                q.command("Page.close", json!({}))?;
                Ok(())
            });
        }
    }

    for w in [1280, 768, 390] {
        section(&results, || {
            let mut s = open(&browser, &shell_url, w, 900, None)?;
            let n = s.evaluate(
                r#"(()=>{const rs=[...document.querySelectorAll('.ed-topbar .ed-btn, .ed-topbar .ed-logo, .ed-topbar .ed-title')]
                    .filter((e)=>!e.closest('.ed-menu')&&e.offsetParent&&getComputedStyle(e).visibility!=='hidden')
                    .map((e)=>e.getBoundingClientRect()).filter((r)=>r.width&&r.height);
                    let hits=0;for(let i=0;i<rs.length;i++)for(let j=i+1;j<rs.length;j++){const a=rs[i],b=rs[j];
                    if(a.left<b.right-1&&b.left<a.right-1&&a.top<b.bottom-1&&b.top<a.bottom-1)hits++}return hits})()"#,
            )?;
            check(
                &results,
                n == 0,
                format!("{w}px: no two bar controls overlap ({n})"),
            );
            s.command("Page.close", json!({}))?;
            Ok(())
        });
    }

    let results = results.into_inner();
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-menus-ia-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
