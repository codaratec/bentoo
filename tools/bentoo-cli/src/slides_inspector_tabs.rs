// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides inspector-tabs browser rig.
//! The original wrapper is pinned; every scenario comes from Rust/CDP without
//! Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-inspector-tabs-browser.mjs";
const PIN: &str = "93e2262b56779e6dc6e57cf1a534d9829864abde29842ac600eeb168ec0adfbc";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const SHIFT: u32 = 8;
const LOAD: &str = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));const txt=(id,x)=>({id,type:'text',x,y:100,w:400,h:100,rotation:0,opacity:1,html:id.toUpperCase(),fontSize:32,color:'#1E2A3A'});d.slides=[{id:'s1',background:'#ffffff',notes:'',elements:[txt('a',100),txt('b',700)]}];window.bento.loadDoc(JSON.stringify(d));return true})()"#;

#[derive(Clone, Copy)]
struct Words {
    format: &'static str,
    animate: &'static str,
    interact: &'static str,
    text: &'static str,
    fill: &'static str,
    stroke: &'static str,
    shadow: &'static str,
    blur: &'static str,
    anim: &'static str,
    morph: &'static str,
    inter: &'static str,
    slide: &'static str,
    layout: &'static str,
    role_sec: &'static str,
    theme: &'static str,
    deck: &'static str,
    trans: &'static str,
    exp: &'static str,
    role: &'static str,
    empty: &'static str,
    measure_w: &'static str,
    measure_h: &'static str,
}

const EN: Words = Words {
    format: "Format",
    animate: "Animate",
    interact: "Interact",
    text: "Text",
    fill: "Fill",
    stroke: "Stroke",
    shadow: "Shadow",
    blur: "Blur",
    anim: "Animation",
    morph: "Morph",
    inter: "Interactivity",
    slide: "Slide",
    layout: "Layout",
    role_sec: "Placeholder role",
    theme: "Theme",
    deck: "Deck",
    trans: "Transition",
    exp: "Export",
    role: "Layout role",
    empty: "Nothing to set here for this selection.",
    measure_w: "W",
    measure_h: "H",
};

const PT: Words = Words {
    format: "Formato",
    animate: "Animar",
    interact: "Interação",
    text: "Texto",
    fill: "Preenchimento",
    stroke: "Contorno",
    shadow: "Sombra",
    blur: "Desfoque",
    anim: "Animação",
    morph: "Morph",
    inter: "Interatividade",
    slide: "Slide",
    layout: "Layout",
    role_sec: "Função do espaço reservado",
    theme: "Tema",
    deck: "Documento",
    trans: "Transição",
    exp: "Exportar",
    role: "Função no layout",
    empty: "Nada a ajustar aqui para esta seleção.",
    measure_w: "L",
    measure_h: "A",
};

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

fn approve(root: &Path) -> io::Result<(String, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides inspector-tabs original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        )
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn arrive(browser: &Browser, shell: &str, locale: &str) -> io::Result<Page> {
    let lang = if locale == "pt-BR" { "pt-BR" } else { "en" };
    let init = format!(
        "(()=>{{if(!sessionStorage.getItem('seeded')){{localStorage.setItem('bento-panel-tab','\"show\"');sessionStorage.setItem('seeded','1')}}try{{localStorage.setItem('bento-lang','{lang}')}}catch(e){{}}}})()"
    );
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":locale}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )?;
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')")?;
    Ok(page)
}

fn mouse(page: &mut Page, kind: &str, x: f64, y: f64, buttons: u32) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,
            "x":x,
            "y":y,
            "button":if kind == "mouseMoved" { "none" } else { "left" },
            "buttons":buttons,
            "clickCount":1,
            "pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn key(
    page: &mut Page,
    kind: &str,
    name: &str,
    code: &str,
    vk: u32,
    modifiers: u32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":kind,"key":name,"code":code,
               "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
    )?;
    Ok(())
}

fn click_center(page: &mut Page, selector: &str, wait: u64) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const b=document.querySelector({selector})?.getBoundingClientRect();if(!b)return null;return {{x:b.x+b.width/2,y:b.y+b.height/2}}}})()",
        selector = json!(selector)
    );
    let value = page.evaluate(&expression)?;
    let x = value["x"]
        .as_f64()
        .ok_or_else(|| invalid("control has no x"))?;
    let y = value["y"]
        .as_f64()
        .ok_or_else(|| invalid("control has no y"))?;
    mouse(page, "mouseMoved", x, y, 0)?;
    mouse(page, "mousePressed", x, y, 1)?;
    mouse(page, "mouseReleased", x, y, 0)?;
    thread::sleep(Duration::from_millis(wait));
    Ok(())
}

fn pick(page: &mut Page, id: &str, shift: bool) -> io::Result<()> {
    if shift {
        key(page, "rawKeyDown", "Shift", "ShiftLeft", 16, SHIFT)?;
    }
    click_center(page, &format!(".ed-stage-scale [data-el-id=\"{id}\"]"), 250)?;
    if shift {
        key(page, "keyUp", "Shift", "ShiftLeft", 16, 0)?;
    }
    Ok(())
}

fn tab_selected(page: &mut Page, name: &str) -> io::Result<bool> {
    let expression = format!(
        "(()=>{{const t=[...document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')].find((x)=>x.textContent.trim().toLowerCase()==={name}.toLowerCase());return t?.getAttribute('aria-selected')==='true'}})()",
        name = json!(name)
    );
    Ok(page.evaluate(&expression)? == true)
}

fn tab_click(page: &mut Page, name: &str) -> io::Result<Vec<String>> {
    let expression = format!(
        "(()=>{{const t=[...document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]')].find((x)=>x.textContent.trim().toLowerCase()==={name}.toLowerCase());if(!t)throw Error('missing tab: '+{name});t.click();return [...document.querySelectorAll('.ed-props > .ed-section, .ed-props > .ed-tab-empty')].filter((h)=>getComputedStyle(h).display!=='none').map((h)=>h.textContent)}})()",
        name = json!(name)
    );
    Ok(strings(page.evaluate(&expression)?))
}

fn shown(page: &mut Page) -> io::Result<Vec<String>> {
    Ok(strings(page.evaluate(
        "[...document.querySelectorAll('.ed-props > .ed-section, .ed-props > .ed-tab-empty')].filter((h)=>getComputedStyle(h).display!=='none').map((h)=>h.textContent)",
    )?))
}

fn strings(value: Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn rows_in(page: &mut Page, section: &str) -> io::Result<Vec<String>> {
    let expression = format!(
        "(()=>{{const h=[...document.querySelectorAll('.ed-props > .ed-section')].find((x)=>x.textContent==={section});return [...(h?.nextElementSibling?.querySelectorAll('.ed-row > span:first-child, .ed-mini > span')??[])].map((n)=>n.textContent)}})()",
        section = json!(section)
    );
    Ok(strings(page.evaluate(&expression)?))
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn ordered(actual: &[String], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected.iter()).all(|(a, e)| a == e)
}

fn run_locale(
    browser: &Browser,
    shell: &str,
    locale: &str,
    l: Words,
) -> io::Result<Vec<(bool, String)>> {
    let mut page = arrive(browser, shell, locale)?;
    let tag = format!("[{locale}]");
    let mut results = Vec::new();
    page.evaluate(LOAD)?;
    thread::sleep(Duration::from_millis(400));

    check(
        &mut results,
        tab_selected(&mut page, l.animate)?,
        format!("{tag} a stored 'show' tab opens on Animate"),
    );
    pick(&mut page, "a", false)?;
    let tabs = page
        .evaluate("document.querySelectorAll('.ed-props .ed-tabs [role=\"tab\"]').length")?
        .as_u64()
        .unwrap_or(0);
    check(&mut results, tabs == 3, format!("{tag} three tabs"));
    let heads_tabs = page.evaluate(
        "!!document.querySelector('.ed-props')?.firstElementChild?.querySelector(':scope > .ed-tabs')",
    )? == true;
    check(
        &mut results,
        heads_tabs,
        format!("{tag} the tabs head the panel"),
    );
    page.evaluate(
        "(()=>{window.__tabField=document.querySelector('.ed-props input.ed-num');return true})()",
    )?;

    let v = tab_click(&mut page, l.format)?;
    check(
        &mut results,
        ordered(
            &v,
            &[
                l.text, l.fill, l.stroke, l.shadow, l.blur, l.role_sec, l.exp,
            ],
        ),
        format!(
            "{tag} Format: the look, in order, Export last ({})",
            v.join(", ")
        ),
    );
    let role_rows = rows_in(&mut page, l.role_sec)?;
    check(
        &mut results,
        role_rows.iter().any(|r| r == l.role),
        format!("{tag} Role sits in its own section, named for what it holds"),
    );
    let block = page.evaluate(
        "(()=>{const b=document.querySelector('.ed-props > .ed-layer-block');const first=[...document.querySelectorAll('.ed-props > .ed-section')][0];return {before:!!b&&!!first&& !!(b.compareDocumentPosition(first)&Node.DOCUMENT_POSITION_FOLLOWING),minis:[...(b?.querySelectorAll('.ed-mini > span')??[])].map((n)=>n.textContent).filter(Boolean),opacity:!!b?.querySelector('.ed-mini[title]'),blend:!!b?.querySelector('select'),tools:b?.querySelectorAll('.ed-toolbar .ed-tool').length??0}})()",
    )?;
    let minis = strings(block["minis"].clone());
    let expected_minis = ["W", "H", "X", "Y"];
    let mapped: Vec<&str> = expected_minis
        .iter()
        .map(|m| match *m {
            "W" => l.measure_w,
            "H" => l.measure_h,
            "X" => "X",
            _ => "Y",
        })
        .collect();
    check(
        &mut results,
        block["before"].as_bool().unwrap_or(false)
            && mapped.iter().all(|m| minis.iter().any(|x| x == m)),
        format!(
            "{tag} the measures head the panel, above every section ({})",
            minis.join(" ")
        ),
    );
    check(
        &mut results,
        block["opacity"].as_bool().unwrap_or(false) && block["blend"].as_bool().unwrap_or(false),
        format!("{tag} blend mode and opacity share the line above them"),
    );
    let tools = block["tools"].as_u64().unwrap_or(0);
    check(
        &mut results,
        tools >= 9,
        format!("{tag} align, flip and the order menu are one toolbar on top ({tools} tools)"),
    );
    let v = tab_click(&mut page, l.animate)?;
    check(
        &mut results,
        ordered(&v, &[l.anim, l.morph]),
        format!("{tag} Animate: motion only ({})", v.join(", ")),
    );
    let v = tab_click(&mut page, l.interact)?;
    check(
        &mut results,
        ordered(&v, &[l.inter]),
        format!("{tag} Interact: behaviour only ({})", v.join(", ")),
    );
    let inter_rows = rows_in(&mut page, l.inter)?;
    check(
        &mut results,
        inter_rows
            .iter()
            .any(|r| r == "Link to" || r == "Vincular a"),
        format!("{tag} links live on Interact"),
    );
    let connected = page.evaluate("window.__tabField?.isConnected===true")? == true;
    check(
        &mut results,
        connected,
        format!("{tag} switching tabs does not rebuild the panel"),
    );
    let layers_in_props = page
        .evaluate("document.querySelectorAll('.ed-props .ed-layers').length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        layers_in_props == 0,
        format!("{tag} the inspector carries no layer list"),
    );

    pick(&mut page, "b", false)?;
    check(
        &mut results,
        tab_selected(&mut page, l.interact)?,
        format!("{tag} the tab holds across a new selection"),
    );
    pick(&mut page, "a", true)?;
    let v = shown(&mut page)?;
    check(
        &mut results,
        ordered(&v, &[l.empty]),
        format!("{tag} an empty tab says so ({})", v.join(", ")),
    );

    key(&mut page, "rawKeyDown", "Escape", "Escape", 27, 0)?;
    key(&mut page, "keyUp", "Escape", "Escape", 27, 0)?;
    thread::sleep(Duration::from_millis(250));
    let v = tab_click(&mut page, l.format)?;
    check(
        &mut results,
        ordered(&v, &[l.slide, l.layout, l.theme, l.deck, l.exp]),
        format!(
            "{tag} the slide's Format: slide, then deck, Export last ({})",
            v.join(", ")
        ),
    );
    let size_home = page
        .evaluate(
            "document.querySelector('.ed-props .ed-page-tiles')?.closest('.ed-section-body')?.previousElementSibling?.dataset.key??''",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        size_home == l.deck,
        format!("{tag} page size is the deck's, not the slide's ({size_home})"),
    );
    let slide_rows = rows_in(&mut page, l.slide)?;
    check(
        &mut results,
        !slide_rows.iter().any(|r| r == l.trans),
        format!("{tag} Transition left the look side"),
    );
    let v = tab_click(&mut page, l.animate)?;
    check(
        &mut results,
        ordered(&v, &[l.trans]),
        format!(
            "{tag} the slide's Animate: its Transition ({})",
            v.join(", ")
        ),
    );
    let v = tab_click(&mut page, l.interact)?;
    check(
        &mut results,
        ordered(&v, &[l.inter]),
        format!("{tag} the slide's Interact ({})", v.join(", ")),
    );

    // the side column
    click_center(&mut page, ".ed-side-tabs [data-view=\"layers\"]", 150)?;
    let side = page.evaluate(
        "document.querySelectorAll('.ed-side-layers .ed-layer').length===2 && !document.querySelector('.ed-thumbs')?.getClientRects().length",
    )? == true;
    check(
        &mut results,
        side,
        format!("{tag} Layers replaces the thumbnails in the side column"),
    );
    click_center(&mut page, ".ed-side-layers .ed-layer", 200)?;
    let sel = page
        .evaluate("window.bento.selection.length")?
        .as_u64()
        .unwrap_or(0);
    check(
        &mut results,
        sel == 1,
        format!("{tag} clicking a layer row selects"),
    );
    tab_click(&mut page, l.animate)?;
    // The editor warns on beforeunload while the store is dirty; Playwright's
    // reload() accepts that dialog implicitly, so accept it in the CDP loop.
    page.set_accept_dialogs(true);
    page.evaluate("(()=>{window.__nativeTabsOldContext=true;return true})()")?;
    page.command("Page.reload", json!({"ignoreCache":true}))?;
    page.wait(
        "!window.__nativeTabsOldContext && !!document.querySelector('.ed-props .ed-tabs') && !!document.querySelector('.ed-side-tabs')",
    )?;
    check(
        &mut results,
        tab_selected(&mut page, l.animate)?,
        format!("{tag} the tab holds across a reload"),
    );
    let side_layers = page
        .evaluate(
            "document.querySelector('.ed-side-tabs [data-view=\"layers\"]')?.getAttribute('aria-selected')==='true'",
        )? == true;
    check(
        &mut results,
        side_layers,
        format!("{tag} so does the side view"),
    );
    let found = errors(&mut page);
    check(
        &mut results,
        found.is_empty(),
        if found.is_empty() {
            format!("{tag} no page errors")
        } else {
            format!("{tag} no page errors: {}", found.join(" | "))
        },
    );
    page.command("Page.close", json!({}))?;
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-inspector-tabs-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let browser = Browser::launch()?;
    let mut results = Vec::new();
    results.extend(run_locale(&browser, &shell, "en-US", EN)?);
    results.extend(run_locale(&browser, &shell, "pt-BR", PT)?);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-inspector-tabs-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
                "locales":["en-US","pt-BR"],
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
            "{failed} slides inspector-tabs browser checks failed"
        )));
    }
    println!("slides inspector tabs: Format/Animate/Interact, side Layers view and reload persistence in both languages");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_inspector_tabs_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-inspector-tabs-browser"));
        assert!(!handles("test-slides-paste-position-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(EN.animate, "Animate");
        assert_eq!(PT.format, "Formato");
    }
}
