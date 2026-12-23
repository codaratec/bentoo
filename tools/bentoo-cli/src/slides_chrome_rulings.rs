// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides chrome-rulings rig.
//! The original wrapper is pinned; D2/D4/D8 rulings, responsive bars, focus
//! rings and theme shadows are measured in Chrome over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-chrome-rulings-browser.mjs";
const PIN: &str = "a4e8ab7854b7e78017740aa8b01a6ef87dd08559a4f6d04ec06b41366b7f89b4";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-topbar .ed-split-caret')";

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
        return Err(invalid("slides chrome-rulings original source changed; review its complete body before updating the pin"));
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

fn viewport(page: &mut Page, width: u32, height: u32) -> io::Result<()> {
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn theme(page: &mut Page, name: &str) -> io::Result<()> {
    page.evaluate(&format!(
        "document.documentElement.dataset.theme={};true",
        json!(name)
    ))?;
    Ok(())
}

fn close_all(page: &mut Page) -> io::Result<()> {
    page.evaluate("document.querySelectorAll('.ed-dropdown.open').forEach((d)=>d.classList.remove('open'));document.querySelectorAll('.ed-about-overlay').forEach((o)=>o.remove());true")?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn open_save(page: &mut Page) -> io::Result<()> {
    page.evaluate("document.querySelector('.ed-split-caret').click();true")?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn key(
    page: &mut Page,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
    text: Option<&str>,
) -> io::Result<()> {
    let down = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    for kind in [down, "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == down { modifiers } else { 0 }
        });
        if kind == down {
            if let Some(value) = text {
                params["text"] = json!(value);
                params["unmodifiedText"] = json!(value);
            }
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: i32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,
            "button":if buttons > 0 || kind == "mouseReleased" { "left" } else { "none" },
            "buttons":buttons,"clickCount":1,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector({});if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(selector)
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(page, kind, x, y, if kind == "mousePressed" { 1 } else { 0 })?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn rgb(s: &str) -> Option<[f64; 3]> {
    let nums: Vec<f64> = s
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter_map(|p| p.parse().ok())
        .collect();
    if nums.len() < 3 {
        return None;
    }
    let scale = if s.starts_with("color(") { 255.0 } else { 1.0 };
    Some([nums[0] * scale, nums[1] * scale, nums[2] * scale])
}

fn lum([r, g, b]: [f64; 3]) -> f64 {
    let c = |v: f64| {
        let x = v / 255.0;
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (Some(a), Some(b)) = (rgb(a), rgb(b)) else {
        return 0.0;
    };
    let (x, y) = (lum(a), lum(b));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

fn px(value: &Value) -> f64 {
    value
        .as_str()
        .unwrap_or("")
        .trim_end_matches("px")
        .parse::<f64>()
        .unwrap_or(0.0)
}

fn ring(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const a=document.activeElement,c=getComputedStyle(a);const probe=document.createElement('div');probe.style.color='var(--accent-ink)';document.body.appendChild(probe);const accentInk=getComputedStyle(probe).color;probe.remove();const bgEl=a.closest('.ed-menu')??document.querySelector('.ed-topbar');return {cls:a.className,style:c.outlineStyle,width:c.outlineWidth,color:c.outlineColor,offset:c.outlineOffset,accentInk,bg:getComputedStyle(bgEl).backgroundColor,visible:a.matches(':focus-visible')}})()",
    )
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-chrome-rulings-browser"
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
    let url = reqwest::Url::from_file_path(root.join(SHELL))
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string();
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_accept_dialogs(true);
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
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;

    // --- 1. D2: one-line described rows
    open_save(&mut page)?;
    let save = page.evaluate("[...document.querySelectorAll('.ed-save-menu > .ed-btn')].map((b)=>{const id=b.getAttribute('aria-describedby'),d=id&&document.getElementById(id),r=d?.getBoundingClientRect();return {name:b.getAttribute('aria-label')??b.textContent.trim(),h:b.getBoundingClientRect().height,title:b.title,desc:d?.textContent??'',hidden:!!(d&&r.width<=1&&r.height<=1),inRow:!!(d&&b.contains(d)),second:!!b.querySelector('.ed-mi-desc')}})")?;
    let save = save.as_array().cloned().unwrap_or_default();
    let described: Vec<&Value> = save
        .iter()
        .filter(|x| x["desc"].as_str().is_some_and(|s| !s.is_empty()))
        .collect();
    check(
        &mut results,
        save.len() >= 3 && described.len() == save.len(),
        format!(
            "{} of {} Save rows carry a description — Save holds only the ways to save",
            described.len(),
            save.len()
        ),
    );
    let heights = save
        .iter()
        .map(|x| format!("{}", x["h"].as_f64().unwrap_or(0.0).round()))
        .collect::<Vec<_>>();
    check(
        &mut results,
        save.iter()
            .all(|x| (x["h"].as_f64().unwrap_or(0.0) - 30.0).abs() <= 0.5 && x["second"] == false),
        format!("every row is one 30px line ({})", heights.join("/")),
    );
    check(
        &mut results,
        described.iter().all(|x| x["title"] == x["desc"]),
        "the description is the row's hover tooltip (title)",
    );
    check(
        &mut results,
        described
            .iter()
            .all(|x| x["hidden"] == true && x["inRow"] == true),
        "…and the same text is the aria-describedby target, visually hidden inside the row",
    );

    page.evaluate("document.querySelector('.ed-split-caret').click();document.querySelector('.ed-logo').click();true")?;
    thread::sleep(Duration::from_millis(150));
    let file = page.evaluate("[...document.querySelectorAll('.ed-file-menu > .ed-btn')].map((b)=>({h:b.getBoundingClientRect().height,d:!!b.getAttribute('aria-describedby'),name:b.getAttribute('aria-label')??b.textContent.trim()}))")?;
    let file = file.as_array().cloned().unwrap_or_default();
    let n_desc = file.iter().filter(|x| x["d"] == true).count();
    check(
        &mut results,
        file.len() >= 10
            && n_desc >= 9
            && file
                .iter()
                .all(|x| (x["h"].as_f64().unwrap_or(0.0) - 30.0).abs() <= 0.5),
        format!(
            "the File menu's {} rows are the same one-line, described rows",
            file.len()
        ),
    );
    let replace = file
        .iter()
        .filter(|x| x["name"].as_str().unwrap_or("") == "Replace from JSON…")
        .count();
    check(
        &mut results,
        replace == 1,
        "a described row keeps its bare name (\"Replace from JSON…\"), not name+description",
    );
    page.evaluate("document.querySelector('.ed-logo').click();document.querySelector('.ed-split-caret').click();true")?;
    thread::sleep(Duration::from_millis(150));
    let menu_w = page
        .evaluate("document.querySelector('.ed-save-menu').getBoundingClientRect().width")?
        .as_f64()
        .unwrap_or(0.0);
    check(
        &mut results,
        (240.0..=264.5).contains(&menu_w),
        format!("the list keeps spaces' width for it ({menu_w:.1}px, 240–264)"),
    );
    close_all(&mut page)?;
    viewport(&mut page, 1280, 260)?;
    open_save(&mut page)?;
    let fit = page.evaluate("(()=>{const m=document.querySelector('.ed-save-menu'),last=m.lastElementChild;last.scrollIntoView({block:'nearest'});return {bottom:Math.round(m.getBoundingClientRect().bottom),lastBottom:Math.round(last.getBoundingClientRect().bottom),vh:innerHeight}})()")?;
    check(
        &mut results,
        fit["bottom"].as_i64().unwrap_or(0) <= fit["vh"].as_i64().unwrap_or(0)
            && fit["lastBottom"].as_i64().unwrap_or(0) <= fit["vh"].as_i64().unwrap_or(0),
        format!(
            "at 260px tall the list ends on screen ({} ≤ {}) and its last row scrolls into reach",
            fit["bottom"], fit["vh"]
        ),
    );
    close_all(&mut page)?;
    viewport(&mut page, 1440, 900)?;
    theme(&mut page, "light")?;
    viewport(&mut page, 1440, 768)?;
    page.evaluate("document.querySelector('.ed-btn-share').click();true")?;
    thread::sleep(Duration::from_millis(200));
    let share = page.evaluate("[...document.querySelectorAll('.ed-share-pop .ed-share-btn')].map((b)=>{const id=b.getAttribute('aria-describedby'),d=id&&document.getElementById(id),r=d?.getBoundingClientRect();return {title:b.title,desc:d?.textContent??'',hidden:!!(d&&r.width<=1&&r.height<=1&&b.contains(d)),tall:b.getBoundingClientRect().height}})")?;
    let share = share.as_array().cloned().unwrap_or_default();
    let shared: Vec<&Value> = share
        .iter()
        .filter(|x| x["desc"].as_str().is_some_and(|s| !s.is_empty()))
        .collect();
    check(
        &mut results,
        share.len() >= 5 && shared.len() == share.len(),
        format!("Share's {} actions each carry a description", share.len()),
    );
    check(
        &mut results,
        shared
            .iter()
            .all(|x| x["title"] == x["desc"] && x["hidden"] == true),
        "as the hover tooltip, and as a visually hidden aria-describedby target in the row",
    );
    let tall = share
        .iter()
        .map(|x| x["tall"].as_f64().unwrap_or(0.0).round().to_string())
        .collect::<Vec<_>>();
    check(
        &mut results,
        share
            .iter()
            .all(|x| x["tall"].as_f64().unwrap_or(0.0) <= 36.0),
        format!("every Share row is one line ({}px tall)", tall.join("/")),
    );
    let look = page.evaluate("(()=>{const rows=[...document.querySelectorAll('.ed-share-pop > .ed-share-btn')];const clear=(c)=>c==='rgba(0, 0, 0, 0)'||c==='transparent';const boxed=rows.filter((b)=>{const c=getComputedStyle(b);return !clear(c.backgroundColor)||!clear(c.borderTopColor)}).length;const gaps=[];for(let i=1;i<rows.length;i++)if(rows[i].previousElementSibling===rows[i-1])gaps.push(Math.round(rows[i].getBoundingClientRect().top-rows[i-1].getBoundingClientRect().bottom));return {boxed,primary:rows.filter((b)=>b.classList.contains('ed-btn-primary')).length,gaps}})()")?;
    check(&mut results, look["boxed"] == 0 && look["primary"] == 0, format!("Share's actions are plain rows at rest — no fill, no frame, no primary ({} boxed, {} primary)", look["boxed"], look["primary"]));
    let gaps = look["gaps"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default();
    check(
        &mut results,
        look["gaps"]
            .as_array()
            .is_some_and(|a| a.len() >= 4 && a.iter().all(|v| v == 0)),
        format!("adjacent Share rows touch, as in Save as (gaps {gaps})"),
    );
    let share_bottom = page
        .evaluate(
            "Math.round(document.querySelector('.ed-share-pop').getBoundingClientRect().bottom)",
        )?
        .as_i64()
        .unwrap_or(0);
    let until = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < until {
        let ready = page.evaluate(
            "(()=>{const c=window.bento?.doc?.collab;return !!(c&&(c.owner||c.writerPub))})()",
        )? == true;
        if ready {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    page.evaluate("(()=>{try{localStorage.setItem('bento-author','Jordan Whitaker')}catch{};document.fonts.ready.then(()=>{const b=document.querySelector('.ed-btn-share');b.click();b.click()});return true})()")?;
    thread::sleep(Duration::from_millis(400));
    let me = page.evaluate("(async()=>{await document.fonts.ready;await new Promise((r)=>requestAnimationFrame(()=>requestAnimationFrame(r)));const who=document.querySelector('.ed-share-me .who'),where=document.querySelector('.ed-share-me .where'),row=document.querySelector('.ed-share-me');const cut=(e)=>e.scrollWidth>e.clientWidth+1;const w=(e)=>`${e.scrollWidth}/${e.clientWidth}`;return {who:who.textContent,where:where.textContent,whoCut:cut(who),keyCut:cut(where),over:row.scrollWidth>row.clientWidth+1,why:`row ${w(row)}, name ${w(who)}, key ${w(where)}; face ${getComputedStyle(who).fontFamily.split(',')[0]}; fonts ${document.fonts.status}`}})()")?;
    check(
        &mut results,
        me["where"].as_str().unwrap_or("").contains('·'),
        format!(
            "the row shows a key fingerprint to give way (\"{}\")",
            me["where"]
        ),
    );
    check(&mut results, me["whoCut"] == false && me["keyCut"] == true && me["over"] == false, format!("your own People row keeps \"{}\" whole and ellipses the key instead (name cut: {}, key cut: {}){}", me["who"], me["whoCut"], me["keyCut"], if me["whoCut"] == true || me["keyCut"] != true || me["over"] == true { format!(" — {}", me["why"]) } else { String::new() }));
    check(
        &mut results,
        share_bottom <= 768,
        format!("the Share menu ends on a 768px laptop screen (bottom {share_bottom})"),
    );
    viewport(&mut page, 1440, 900)?;
    close_all(&mut page)?;
    theme(&mut page, "light")?;

    // --- 2. D4 dialog titles
    page.evaluate("document.querySelector('.ed-topbar [data-cmd=\"help\"]').click();true")?;
    thread::sleep(Duration::from_millis(200));
    let title = page.evaluate("(()=>{const h=document.querySelector('.ed-about-overlay h2');const c=getComputedStyle(h);return `${c.fontSize}/${c.fontWeight}`})()")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        title == "17px/650",
        format!("shortcuts dialog title {title}"),
    );

    // --- 3. D8 help shortcuts
    let k = page.evaluate("(()=>{const kbd=document.querySelector('.ed-keys-row kbd');const rights=[...document.querySelectorAll('.ed-keys-keys')].map((x)=>x.getBoundingClientRect().right);return {font:getComputedStyle(kbd).fontFamily,spread:Math.max(...rights)-Math.min(...rights)}})()")?;
    let font = k["font"].as_str().unwrap_or("");
    check(
        &mut results,
        !font.to_lowercase().contains("mono"),
        format!(
            "shortcut face is not monospace ({})",
            font.split(',').next().unwrap_or("")
        ),
    );
    check(
        &mut results,
        k["spread"].as_f64().unwrap_or(999.0) <= 1.0,
        format!(
            "shortcuts end on one right edge (spread {:.1}px)",
            k["spread"].as_f64().unwrap_or(999.0)
        ),
    );
    close_all(&mut page)?;
    page.evaluate("document.querySelector('.ed-logo').click();document.querySelector('.ed-file-menu [data-cmd=\"version-history\"]').click();true")?;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < until {
        if page.evaluate("!!document.querySelector('.ed-version-box h2')")? == true {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let title = page.evaluate("(()=>{const h=document.querySelector('.ed-about-overlay h2');const c=getComputedStyle(h);return `${c.fontSize}/${c.fontWeight}`})()")?.as_str().unwrap_or("").to_string();
    check(
        &mut results,
        title == "17px/650",
        format!("Version history title {title}"),
    );
    close_all(&mut page)?;

    // --- 4. compact caret
    viewport(&mut page, 1100, 800)?;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < until {
        let ready = page.evaluate("(()=>{const b=document.querySelector('.ed-topbar');return b.classList.contains('ed-bar-compact')&&!b.classList.contains('ed-bar-fold')})()")? == true;
        if ready {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let caret = page.evaluate("(()=>{const s=document.querySelector('.ed-split-caret .ed-caret'),r=s.getBoundingClientRect();return {w:r.width,text:s.textContent,disp:getComputedStyle(s).display}})()")?;
    check(
        &mut results,
        caret["disp"] != "none" && caret["w"].as_f64().unwrap_or(0.0) > 0.0 && caret["text"] == "▾",
        format!(
            "▾ is drawn ({}, {:.1}px)",
            caret["disp"],
            caret["w"].as_f64().unwrap_or(0.0)
        ),
    );
    let caret_name = page.evaluate("(()=>{const b=document.querySelector('.ed-split-caret');return JSON.stringify({aria:b.getAttribute('aria-label'),title:b.title,text:b.textContent.trim(),label:b.getAttribute('aria-labelledby')})})()")?.to_string();
    let caret_named = page.evaluate("(()=>{const b=document.querySelector('.ed-split-caret');const n=b.getAttribute('aria-label')??b.title??b.textContent.replace(/\\s+/g,' ').trim();return n==='Save options — a copy, a new deck, a password'})()")? == true;
    check(&mut results, caret_named, format!("the caret is still named \"Save options — a copy, a new deck, a password\", not \"▾\" ({caret_name})"));

    // --- 5. phone rows
    viewport(&mut page, 390, 844)?;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < until {
        if page
            .evaluate("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold')")?
            == true
        {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    page.evaluate("(()=>{[...document.querySelectorAll('.ed-topbar .ed-phone-only > .ed-btn')].find((b)=>b.textContent.includes('⋯')).click();return true})()")?;
    thread::sleep(Duration::from_millis(200));
    let rows = page.evaluate("(()=>{const menu=[...document.querySelectorAll('.ed-dropdown.open > .ed-menu')].pop();return [...menu.querySelectorAll(':scope > .ed-btn')].filter((b)=>b.getBoundingClientRect().width).map((b)=>{const kid=b.firstElementChild.getBoundingClientRect(),r=b.getBoundingClientRect();return {name:b.textContent.trim().slice(0,20),inset:kid.left-r.left,jc:getComputedStyle(b).justifyContent}})})()")?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let centred: Vec<&Value> = rows
        .iter()
        .filter(|r| r["jc"] == "center" || r["inset"].as_f64().unwrap_or(0.0) > 20.0)
        .collect();
    let centred_note = if centred.is_empty() {
        String::new()
    } else {
        format!(
            " — centred: {}",
            centred
                .iter()
                .map(|r| format!(
                    "{} ({:.0}px)",
                    r["name"],
                    r["inset"].as_f64().unwrap_or(0.0)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    check(
        &mut results,
        rows.len() >= 5 && centred.is_empty(),
        format!("{} rows, all start-aligned{centred_note}", rows.len()),
    );
    close_all(&mut page)?;
    viewport(&mut page, 1440, 900)?;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < until {
        if page
            .evaluate("document.querySelector('.ed-topbar')?.classList.contains('ed-bar-fold')")?
            != true
        {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    // --- 6. focus ring in both themes
    for th in ["light", "dark"] {
        theme(&mut page, th)?;
        let _ = click_selector(&mut page, ".ed-title")?;
        key(&mut page, "Tab", "Tab", 9, 8, None)?;
        let bar = ring(&mut page)?;
        let ok_ring = bar["visible"] == true
            && bar["style"] == "solid"
            && bar["width"] == "2px"
            && bar["color"] == bar["accentInk"]
            && px(&bar["offset"]) >= 2.0;
        check(&mut results, ok_ring, format!("{th}: a bar control shows a 2px --accent-ink ring outside it ({}: {} {} {} vs {} offset {}, visible {})", bar["cls"], bar["style"], bar["width"], bar["color"], bar["accentInk"], bar["offset"], bar["visible"]));
        let r1 = contrast(
            bar["color"].as_str().unwrap_or(""),
            bar["bg"].as_str().unwrap_or(""),
        );
        check(
            &mut results,
            r1 >= 3.0,
            format!("{th}: bar ring {r1:.2}:1 on the bar ≥ 3"),
        );
        page.evaluate("document.querySelector('.ed-split-caret').focus();true")?;
        key(&mut page, "Enter", "Enter", 13, 0, Some("\r"))?;
        key(&mut page, "Tab", "Tab", 9, 0, None)?;
        let row = ring(&mut page)?;
        let ok_row = row["visible"] == true
            && row["cls"].as_str().unwrap_or("").contains("ed-btn")
            && row["style"] == "solid"
            && px(&row["offset"]) < 0.0;
        check(
            &mut results,
            ok_row,
            format!(
                "{th}: a menu row's ring sits inside it (offset {})",
                row["offset"]
            ),
        );
        let r2 = contrast(
            row["color"].as_str().unwrap_or(""),
            row["bg"].as_str().unwrap_or(""),
        );
        check(
            &mut results,
            r2 >= 3.0,
            format!("{th}: row ring {r2:.2}:1 on the menu ≥ 3"),
        );
        close_all(&mut page)?;
    }

    // --- 7. dark menu shadow
    let mut shadows = std::collections::BTreeMap::new();
    for th in ["light", "dark"] {
        theme(&mut page, th)?;
        open_save(&mut page)?;
        shadows.insert(
            th,
            page.evaluate("getComputedStyle(document.querySelector('.ed-save-menu')).boxShadow")?
                .as_str()
                .unwrap_or("")
                .to_string(),
        );
        close_all(&mut page)?;
    }
    let light = shadows.get("light").map(String::as_str).unwrap_or("");
    let dark = shadows.get("dark").map(String::as_str).unwrap_or("");
    check(
        &mut results,
        light.contains("rgba(20, 30, 45, 0.14)"),
        format!("light keeps navy at 14% ({light})"),
    );
    check(
        &mut results,
        dark != light && dark.contains("rgba(0, 0, 0, 0.5)"),
        format!("dark has its own, black at 50% ({dark})"),
    );

    // --- 8. canvas viewport rules
    let scroll = page.evaluate("(()=>{const s=getComputedStyle(document.querySelector('.ed-scroll'));return {callout:s.webkitTouchCallout,flex:s.flex}})()")?;
    let callout = scroll["callout"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or("undefined".into());
    check(
        &mut results,
        scroll["flex"] != "0 0 auto" && (scroll["callout"].is_null() || callout == "none"),
        format!(
            "the canvas viewport keeps its own rules, not the side tabs' (flex {}, callout {})",
            scroll["flex"], callout
        ),
    );

    let errors = exceptions(&mut page);
    let error_note = if errors.is_empty() {
        String::new()
    } else {
        format!(": {}", errors.join(" | "))
    };
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors{error_note}"),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-chrome-rulings-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
