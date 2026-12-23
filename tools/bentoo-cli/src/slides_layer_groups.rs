// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides layer-groups rig.
//! The original wrapper is pinned; grouping, folding, right-click menus,
//! in-place rename and Shift-click group entry run in Chrome via CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-layer-groups-browser.mjs";
const PIN: &str = "1008530817c4d490264015344703e5ed5aa00d4bf9ce9cced7855859649a3a13";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const BOOT: &str =
    "!!window.bento?.doc && !!document.querySelector('.ed-stage-scale [data-el-id]')";
const INIT: &str = "(()=>{try{localStorage.setItem('bento-side-view','layers');localStorage.setItem('bento-notes-open','1')}catch{};return true})()";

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
            "slides layer-groups original source changed; review its complete body before updating the pin",
        ));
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

#[allow(clippy::too_many_arguments)]
fn mouse(
    page: &mut Page,
    kind: &str,
    x: f64,
    y: f64,
    buttons: i32,
    modifiers: u32,
    button: &str,
    click_count: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":modifiers,
            "button":if kind == "mouseMoved" { "none" } else { button },
            "buttons":buttons,"clickCount":click_count,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn hold(page: &mut Page, key: &str, code: &str, vk: u32, mask: u32, down: bool) -> io::Result<()> {
    page.command(
        "Input.dispatchKeyEvent",
        json!({
            "type":if down { "rawKeyDown" } else { "keyUp" },
            "key":key,"code":code,"windowsVirtualKeyCode":vk,
            "nativeVirtualKeyCode":vk,"modifiers":if down { mask } else { 0 }
        }),
    )?;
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
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type":kind,"key":name,"code":code,
            "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
            "modifiers":if kind == "keyDown" { modifiers } else { 0 }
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

fn click(page: &mut Page, selector: &str, modifiers: u32) -> io::Result<bool> {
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
            modifiers,
            "left",
            1,
        )?;
    }
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn dblclick(page: &mut Page, selector: &str) -> io::Result<bool> {
    let Some((x, y)) = point(page, selector)? else {
        return Ok(false);
    };
    mouse(page, "mouseMoved", x, y, 0, 0, "left", 1)?;
    mouse(page, "mousePressed", x, y, 1, 0, "left", 1)?;
    mouse(page, "mouseReleased", x, y, 0, 0, "left", 1)?;
    mouse(page, "mousePressed", x, y, 1, 0, "left", 2)?;
    mouse(page, "mouseReleased", x, y, 0, 0, "left", 2)?;
    thread::sleep(Duration::from_millis(150));
    Ok(true)
}

fn right_menu(page: &mut Page, selector: &str, label: &str) -> io::Result<bool> {
    let Some((x, y)) = point(page, selector)? else {
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            page,
            kind,
            x,
            y,
            if kind == "mousePressed" { 2 } else { 0 },
            0,
            "right",
            1,
        )?;
    }
    thread::sleep(Duration::from_millis(200));
    let item = format!(
        "(()=>{{const e=[...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].find((x)=>x.textContent.trim().startsWith({}));if(!e||e.disabled)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(label)
    );
    let v = page.evaluate(&item)?;
    let (Some(ix), Some(iy)) = (v["x"].as_f64(), v["y"].as_f64()) else {
        key(page, "Escape", "Escape", 27, 0, None)?;
        thread::sleep(Duration::from_millis(150));
        return Ok(false);
    };
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        mouse(
            page,
            kind,
            ix,
            iy,
            if kind == "mousePressed" { 1 } else { 0 },
            0,
            "left",
            1,
        )?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(true)
}

fn load(page: &mut Page, elements: Value) -> io::Result<()> {
    page.evaluate(&format!(
        "(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{{id:'s1',background:'#ffffff',transition:'none',notes:'',elements:{}}}];return !!window.bento.loadDoc(JSON.stringify(d))}})()",
        json!(elements)
    ))?;
    thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn box_el(id: &str, x: i64, y: i64, extra: Value) -> Value {
    let mut v = json!({
        "id":id,"type":"shape","shape":"rect","x":x,"y":y,"w":160,"h":100,
        "rotation":0,"opacity":1,"fill":"#5E7699"
    });
    if let (Some(obj), Some(ext)) = (v.as_object_mut(), extra.as_object()) {
        for (k, val) in ext {
            obj.insert(k.clone(), val.clone());
        }
    }
    v
}

fn order(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate(
            "window.bento.doc.slides[0].elements.map((e)=>e.id+(e.groupId?'*':'')).join(' ')",
        )?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn sel(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("window.bento.selection.slice().sort().join(',')")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn rows(page: &mut Page) -> io::Result<Vec<String>> {
    Ok(page
        .evaluate("[...document.querySelectorAll('.ed-side-layers .ed-layers > .ed-layer')].map((r)=>r.dataset.group?'['+r.querySelector('.ed-layer-label').textContent+']':(r.classList.contains('grouped')?'  ':'')+r.dataset.id)")?
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default())
}

fn pick(page: &mut Page, id: &str, shift: bool, ctrl: bool) -> io::Result<()> {
    let mask = if shift {
        8
    } else if ctrl {
        2
    } else {
        0
    };
    if shift {
        hold(page, "Shift", "ShiftLeft", 16, 8, true)?;
    } else if ctrl {
        hold(page, "Control", "ControlLeft", 17, 2, true)?;
    }
    let _ = click(
        page,
        &format!(".ed-stage-scale [data-el-id=\"{id}\"]"),
        mask,
    )?;
    if shift {
        hold(page, "Shift", "ShiftLeft", 16, 0, false)?;
    } else if ctrl {
        hold(page, "Control", "ControlLeft", 17, 0, false)?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn edit_field(page: &mut Page, value: &str, enter: bool) -> io::Result<()> {
    let expr = format!(
        "(()=>{{const e=document.querySelector('.ed-side-layers .ed-layer-rename');if(!e)return false;e.focus();e.value={};e.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
        json!(value)
    );
    page.evaluate(&expr)?;
    if enter {
        key(page, "Enter", "Enter", 13, 0, Some("\r"))?;
    } else {
        key(page, "Escape", "Escape", 27, 0, None)?;
    }
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-layer-groups-browser"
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
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":INIT}),
    )?;
    page.set_accept_dialogs(false);
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;

    load(
        &mut page,
        json!([
            box_el("back", 40, 40, json!({"w":1100,"h":600,"fill":"#eeeeee"})),
            box_el("a", 100, 100, json!({})),
            box_el("mid", 400, 100, json!({})),
            box_el("b", 700, 100, json!({}))
        ]),
    )?;
    check(
        &mut results,
        page.evaluate("!!document.querySelector('.ed-side-layers').offsetParent")? == true,
        "the Layers view is open in the side column",
    );

    pick(&mut page, "a", false, false)?;
    pick(&mut page, "b", true, false)?;
    key(&mut page, "g", "KeyG", 71, 2, Some("g"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        order(&mut page)? == "back mid a* b*",
        format!(
            "the members gather where the topmost was ({})",
            order(&mut page)?
        ),
    );
    key(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        order(&mut page)? == "back a mid b",
        format!(
            "one undo takes back the gathering and the tags ({})",
            order(&mut page)?
        ),
    );
    key(&mut page, "z", "KeyZ", 90, 10, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    let row_list = rows(&mut page)?;
    check(
        &mut results,
        row_list == ["[Group of 2]", "  b", "  a", "mid", "back"],
        format!(
            "a row for the group, its members under it ({})",
            row_list.join(" | ")
        ),
    );

    key(&mut page, "Escape", "Escape", 27, 0, None)?;
    thread::sleep(Duration::from_millis(150));
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"a\"]", 0)?;
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"a\"]", 0)?;
    check(
        &mut results,
        sel(&mut page)? == "a",
        "a member's row selects just that member",
    );
    let grp = ".ed-side-layers .ed-layer-group";
    let grp_cls = |p: &mut Page| -> io::Result<String> {
        Ok(
            p.evaluate("document.querySelector('.ed-side-layers .ed-layer-group')?.className??''")?
                .as_str()
                .unwrap_or("")
                .to_string(),
        )
    };
    check(
        &mut results,
        !grp_cls(&mut page)?.contains("sel"),
        "and the group's row stays unlit",
    );
    let _ = click(&mut page, grp, 0)?;
    check(
        &mut results,
        sel(&mut page)? == "a,b",
        "the group's row selects the whole group",
    );
    check(
        &mut results,
        grp_cls(&mut page)?.contains("sel"),
        "and lights",
    );

    let _ = click(
        &mut page,
        ".ed-side-layers .ed-layer-group .ed-layer-fold",
        0,
    )?;
    let folded = rows(&mut page)?;
    check(
        &mut results,
        folded == ["[Group of 2]", "mid", "back"],
        "the arrow folds the group to its row",
    );
    let _ = click(
        &mut page,
        ".ed-side-layers .ed-layer-group .ed-layer-fold",
        0,
    )?;
    check(&mut results, rows(&mut page)?.len() == 5, "and unfolds it");

    check(
        &mut results,
        right_menu(
            &mut page,
            ".ed-side-layers .ed-layer[data-id=\"a\"]",
            "Ungroup",
        )?,
        "a member's right-click offers Ungroup",
    );
    check(
        &mut results,
        order(&mut page)? == "back mid a b" && !rows(&mut page)?.iter().any(|r| r.starts_with('[')),
        format!("and Ungroup dissolves the group ({})", order(&mut page)?),
    );
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"mid\"]", 0)?;
    hold(&mut page, "Shift", "ShiftLeft", 16, 8, true)?;
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"back\"]", 8)?;
    hold(&mut page, "Shift", "ShiftLeft", 16, 0, false)?;
    check(
        &mut results,
        sel(&mut page)? == "back,mid",
        "shift-click picks a second row",
    );
    check(
        &mut results,
        right_menu(
            &mut page,
            ".ed-side-layers .ed-layer[data-id=\"back\"]",
            "Group",
        )?,
        "their right-click offers Group",
    );
    let row_list = rows(&mut page)?;
    check(
        &mut results,
        row_list == ["b", "a", "[Group of 2]", "  mid", "  back"],
        format!("and Group makes the group ({})", row_list.join(" | ")),
    );

    load(
        &mut page,
        json!([
            box_el("x1", 100, 100, json!({"groupId":"old"})),
            box_el("y", 400, 100, json!({})),
            box_el("x2", 700, 100, json!({"groupId":"old"}))
        ]),
    )?;
    let row_list = rows(&mut page)?;
    check(
        &mut results,
        row_list == ["[Group of 2]", "  x2", "y", "[Group of 2]", "  x1"],
        format!("each run gets its own group row ({})", row_list.join(" | ")),
    );

    load(
        &mut page,
        json!([
            box_el("back", 40, 40, json!({"w":1100,"h":600,"fill":"#eeeeee"})),
            box_el("a", 100, 100, json!({"groupId":"g"})),
            box_el("b", 400, 300, json!({"groupId":"g"})),
            box_el("c", 800, 100, json!({}))
        ]),
    )?;
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"a\"]", 0)?;
    pick(&mut page, "b", false, false)?;
    check(
        &mut results,
        sel(&mut page)? == "b",
        format!(
            "a member picked from its row, a click on another member picks just that one ({})",
            sel(&mut page)?
        ),
    );
    pick(&mut page, "c", false, false)?;
    pick(&mut page, "a", false, false)?;
    check(
        &mut results,
        sel(&mut page)? == "a,b",
        format!(
            "from outside the group, a click still takes the whole group ({})",
            sel(&mut page)?
        ),
    );

    let name = |p: &mut Page, id: &str| -> io::Result<String> {
        Ok(p.evaluate(&format!(
            "window.bento.doc.slides[0].elements.find((e)=>e.id==={})?.name??''",
            json!(id)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
    };
    let label = |p: &mut Page, selector: &str| -> io::Result<String> {
        Ok(p.evaluate(&format!(
            "document.querySelector({})?.querySelector('.ed-layer-label')?.textContent??''",
            json!(selector)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
    };
    let c_row = ".ed-side-layers .ed-layer[data-id=\"c\"]";
    dblclick(&mut page, &format!("{c_row} .ed-layer-label"))?;
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-side-layers .ed-layer-rename').length")? == 1,
        "double-clicking a row opens its name for editing",
    );
    edit_field(&mut page, "Logo", true)?;
    check(
        &mut results,
        name(&mut page, "c")? == "Logo" && label(&mut page, c_row)? == "Logo",
        format!("Enter keeps the name ({})", label(&mut page, c_row)?),
    );
    key(&mut page, "z", "KeyZ", 90, 2, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    check(
        &mut results,
        name(&mut page, "c")?.is_empty(),
        "one undo takes it back",
    );
    key(&mut page, "z", "KeyZ", 90, 10, Some("z"))?;
    thread::sleep(Duration::from_millis(250));
    dblclick(&mut page, &format!("{c_row} .ed-layer-label"))?;
    edit_field(&mut page, "Nope", false)?;
    check(
        &mut results,
        name(&mut page, "c")? == "Logo",
        "Escape keeps the old name",
    );
    check(
        &mut results,
        right_menu(&mut page, c_row, "Rename")?,
        "the right-click menu offers Rename",
    );
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-side-layers .ed-layer-rename').length")? == 1,
        "and it opens the same field",
    );
    edit_field(&mut page, "", true)?;
    let default_label = label(&mut page, c_row)?;
    check(
        &mut results,
        name(&mut page, "c")?.is_empty()
            && regex::Regex::new(r"^Rectangle( \d+)?$")
                .unwrap()
                .is_match(&default_label),
        format!("an empty name gives the default back ({default_label})"),
    );
    dblclick(&mut page, ".ed-side-layers .ed-layer-group .ed-layer-label")?;
    edit_field(&mut page, "Header", true)?;
    check(
        &mut results,
        label(&mut page, grp)? == "Header",
        format!(
            "a group's row renames the group ({})",
            label(&mut page, grp)?
        ),
    );
    check(&mut results, page.evaluate("window.bento.doc.slides[0].elements.filter((e)=>e.groupId==='g').every((e)=>e.groupName==='Header')")? == true, "the name is on every member");
    check(
        &mut results,
        right_menu(&mut page, grp, "Rename")?
            && page
                .evaluate("document.querySelectorAll('.ed-side-layers .ed-layer-rename').length")?
                == 1,
        "a group's right-click offers Rename too",
    );
    edit_field(&mut page, "", false)?;
    check(
        &mut results,
        right_menu(
            &mut page,
            ".ed-side-layers .ed-layer[data-id=\"a\"]",
            "Ungroup",
        )?,
        "Ungroup",
    );
    check(
        &mut results,
        page.evaluate("window.bento.doc.slides[0].elements.every((e)=>!e.groupName)")? == true,
        "and the group's name goes with it",
    );

    let count = |p: &mut Page| -> io::Result<i64> {
        Ok(p.evaluate("window.bento.doc.slides[0].elements.length")?
            .as_i64()
            .unwrap_or(0))
    };
    let n0 = count(&mut page)?;
    let _ = click(&mut page, c_row, 0)?;
    dblclick(&mut page, &format!("{c_row} .ed-layer-label"))?;
    // fill the field without committing, then click away into notes
    page.evaluate("(()=>{const e=document.querySelector('.ed-side-layers .ed-layer-rename');e.focus();e.value='Badge';e.dispatchEvent(new Event('input',{bubbles:true}));return true})()")?;
    let _ = click(&mut page, ".ed-notespane-text", 0)?;
    check(
        &mut results,
        name(&mut page, "c")? == "Badge",
        "clicking away keeps the name",
    );
    check(
        &mut results,
        page.evaluate("document.activeElement?.classList.contains('ed-notespane-text')")? == true,
        "and the focus stays where the click put it",
    );
    key(&mut page, "Backspace", "Backspace", 8, 0, None)?;
    check(
        &mut results,
        count(&mut page)? == n0,
        format!(
            "a Backspace there deletes no element ({} of {})",
            count(&mut page)?,
            n0
        ),
    );
    dblclick(&mut page, &format!("{c_row} .ed-layer-label"))?;
    page.evaluate("(()=>{const e=document.querySelector('.ed-side-layers .ed-layer-rename');e.focus();e.value='Half typed';e.dispatchEvent(new Event('input',{bubbles:true}));return true})()")?;
    page.evaluate("window.bento.undo();true")?;
    thread::sleep(Duration::from_millis(250));
    let field_val = page
        .evaluate("document.querySelector('.ed-side-layers .ed-layer-rename')?.value??''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        page.evaluate("document.querySelectorAll('.ed-side-layers .ed-layer-rename').length")? == 1
            && field_val == "Half typed",
        format!("a rebuild under the field keeps it open, typing kept ({field_val})"),
    );
    key(&mut page, "Escape", "Escape", 27, 0, None)?;

    load(
        &mut page,
        json!([
            box_el("back", 40, 40, json!({"w":1100,"h":600,"fill":"#eeeeee"})),
            box_el("a", 100, 100, json!({"groupId":"g"})),
            box_el("b", 400, 300, json!({"groupId":"g"}))
        ]),
    )?;
    let _ = click(
        &mut page,
        ".ed-side-layers .ed-layer-group .ed-layer-fold",
        0,
    )?;
    page.evaluate("window.bento.select?.(['a'])??null;true")?;
    if let Some((bx, by)) = point(&mut page, ".ed-stage-scale [data-el-id=\"a\"]")? {
        let (x, y) = (bx - 60.0, by - 30.0);
        hold(&mut page, "Control", "ControlLeft", 17, 2, true)?;
        mouse(&mut page, "mouseMoved", x, y, 0, 2, "left", 1)?;
        mouse(&mut page, "mousePressed", x, y, 1, 2, "left", 1)?;
        mouse(&mut page, "mouseReleased", x, y, 0, 2, "left", 1)?;
        hold(&mut page, "Control", "ControlLeft", 17, 0, false)?;
        thread::sleep(Duration::from_millis(200));
        mouse(&mut page, "mouseMoved", x, y, 0, 0, "right", 1)?;
        mouse(&mut page, "mousePressed", x, y, 2, 0, "right", 1)?;
        mouse(&mut page, "mouseReleased", x, y, 0, 0, "right", 1)?;
        thread::sleep(Duration::from_millis(200));
        let hit = click_text_menu(&mut page, "Rename")?;
        check(
            &mut results,
            hit && page
                .evaluate("document.querySelectorAll('.ed-side-layers .ed-layer-rename').length")?
                == 1,
            "Rename on a member of a folded group opens the group and the field",
        );
        key(&mut page, "Escape", "Escape", 27, 0, None)?;
    }

    load(
        &mut page,
        json!([
            box_el("g1", 100, 300, json!({"groupId":"h"})),
            box_el("g2", 400, 300, json!({"groupId":"h"})),
            box_el("g3", 700, 300, json!({"groupId":"h"})),
            box_el("out", 1000, 300, json!({}))
        ]),
    )?;
    pick(&mut page, "g1", false, true)?;
    check(
        &mut results,
        sel(&mut page)? == "g1",
        "⌘-click enters the group at g1",
    );
    pick(&mut page, "g2", true, false)?;
    pick(&mut page, "g3", true, false)?;
    check(
        &mut results,
        sel(&mut page)? == "g1,g2,g3",
        format!(
            "Shift-click picks the other members one by one ({})",
            sel(&mut page)?
        ),
    );
    pick(&mut page, "g2", true, false)?;
    check(
        &mut results,
        sel(&mut page)? == "g1,g3",
        format!(
            "and a further Shift-click takes out just that member ({})",
            sel(&mut page)?
        ),
    );
    let _ = click(&mut page, ".ed-side-layers .ed-layer[data-id=\"g3\"]", 0)?;
    pick(&mut page, "g1", true, false)?;
    pick(&mut page, "g2", true, false)?;
    pick(&mut page, "g1", true, false)?;
    check(
        &mut results,
        sel(&mut page)? == "g2,g3",
        format!(
            "the same from a member's row in the layer list ({})",
            sel(&mut page)?
        ),
    );
    pick(&mut page, "out", false, false)?;
    pick(&mut page, "g1", false, false)?;
    check(
        &mut results,
        sel(&mut page)? == "g1,g2,g3",
        format!(
            "leaving the group leaves it: a click back on a member takes the whole group ({})",
            sel(&mut page)?
        ),
    );
    pick(&mut page, "g2", true, false)?;
    check(
        &mut results,
        sel(&mut page)?.is_empty(),
        format!(
            "and Shift-click then takes the whole group out ({})",
            sel(&mut page)?
        ),
    );
    let errors = exceptions(&mut page);
    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            errors.first().map(|e| format!(": {e}")).unwrap_or_default()
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-layer-groups-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}

fn click_text_menu(page: &mut Page, prefix: &str) -> io::Result<bool> {
    let v = page.evaluate(&format!(
        "(()=>{{const e=[...document.querySelectorAll('.ed-ctxmenu .ed-ctxmenu-item')].find((x)=>x.textContent.trim().startsWith({}));if(!e||e.disabled)return null;const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        json!(prefix)
    ))?;
    let (Some(x), Some(y)) = (v["x"].as_f64(), v["y"].as_f64()) else {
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
            "left",
            1,
        )?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(true)
}
