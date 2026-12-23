// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged dash context-sensitive properties panel rig.
//! Column-type rows, one number-format control, measured colour wells, bare
//! checkboxes and Money formula columns are exercised over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-dash-panel-context-browser.mjs";
const PIN: &str = "8a882d72563b0afdd2f5c1d436ee54f0106d02c76cd16e6b4312b20be29102ef";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.dg-cell')";
const PANEL_ROWS: &str = r#"(()=>{
  const out=[];let sec='';
  for(const el of document.querySelectorAll('.dp-right .dp-section, .dp-right .dp-row')){
    if(!el.offsetParent)continue;
    if(el.classList.contains('dp-section')){sec=el.textContent.trim();continue}
    const label=el.firstElementChild?.textContent.trim()??'';
    const ctl=el.querySelector('input, select');
    out.push({sec,label,tag:ctl?(ctl.tagName==='SELECT'?'select':ctl.type):'text',
      value:ctl?ctl.value:el.textContent.trim(),placeholder:ctl?.placeholder??''});
  }
  return out
})()"#;
const FIXTURE: &str = r#"(()=>{
  const doc=JSON.parse(JSON.stringify(window.bento.doc));
  const sh=doc.sheets[0];
  sh.columns.push(
    {id:'qty',name:'Qty',type:'number',w:90},
    {id:'done',name:'Done',type:'bool',w:80},
    {id:'tier',name:'Tier',type:'enum',w:90});
  sh.data.qty={enc:'raw',v:[8600,24800,3,12,5,7,9,11]};
  sh.data.done={enc:'raw',v:[true,false,true,false,true,false,true,false]};
  sh.data.tier={enc:'dict',dict:['A','B'],idx:[0,1,0,1,0,1,0,1]};
  doc.sheets[1].cells.D30={v:'2:30 pm'};
  window.bento.loadDoc(JSON.stringify(doc));
  return true
})()"#;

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
            "dash panel context original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("dash packaged shell is missing; build it with bentoo build --app dash")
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

fn eq(results: &mut Vec<(bool, String)>, got: Value, want: Value, message: impl Into<String>) {
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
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
    button: &str,
    buttons: i32,
    clicks: i32,
) -> io::Result<()> {
    page.command(
        "Input.dispatchMouseEvent",
        json!({
            "type":kind,"x":x,"y":y,"modifiers":0,"button":button,"buttons":buttons,
            "clickCount":clicks,"pointerType":"mouse"
        }),
    )?;
    Ok(())
}

fn click_expr(page: &mut Page, expression: &str, clicks: i32) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e={};if(!e)return null;e.scrollIntoView({{block:'center',inline:'nearest'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()",
        expression
    ))?;
    let (Some(x), Some(y)) = (point["x"].as_f64(), point["y"].as_f64()) else {
        return Err(invalid(format!("missing element {expression}")));
    };
    mouse(page, "mouseMoved", x, y, "none", 0, 1)?;
    mouse(page, "mousePressed", x, y, "left", 1, clicks)?;
    mouse(page, "mouseReleased", x, y, "left", 0, clicks)?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelector({})", json!(selector)),
        1,
    )
}

fn select(page: &mut Page, row: u32, col: usize) -> io::Result<()> {
    click_expr(
        page,
        &format!("document.querySelectorAll('.dg-row[data-row=\"{row}\"] .dg-cell:not(.dg-gutter)')[{col}]"),
        1,
    )?;
    thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn open_page(browser: &Browser, url: &str, scheme: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Emulation.setEmulatedMedia",
        json!({"features":[{"name":"prefers-color-scheme","value":scheme}]}),
    )?;
    page.set_mock_routes(vec![
        ("http://".into(), 200, "image/png".into(), Vec::new()),
        ("https://".into(), 200, "image/png".into(), Vec::new()),
    ])?;
    let theme_seed = if scheme == "light" {
        "try{localStorage.setItem('bento-theme','light')}catch{}"
    } else {
        "try{localStorage.removeItem('bento-theme')}catch{}"
    };
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":theme_seed}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait(BOOT)?;
    page.evaluate(FIXTURE)?;
    thread::sleep(Duration::from_millis(300));
    Ok(page)
}

fn panel_rows(page: &mut Page) -> io::Result<Vec<Value>> {
    Ok(page
        .evaluate(PANEL_ROWS)?
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn has(rows: &[Value], label: &str) -> bool {
    rows.iter()
        .any(|r| r["label"].as_str().is_some_and(|s| s == label))
}

fn count(rows: &[Value], label: &str) -> usize {
    rows.iter()
        .filter(|r| r["label"].as_str().is_some_and(|s| s == label))
        .count()
}

fn choose_in(page: &mut Page, label: &str, value: &str) -> io::Result<bool> {
    let found = page.evaluate(&format!(
        "(()=>{{const row=[...document.querySelectorAll('.dp-right .dp-row')].find(r=>r.firstElementChild?.textContent.trim()==={label});const sel=row?.querySelector('select');if(!sel)return false;sel.value={value};sel.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        label = json!(label),
        value = json!(value)
    ))?;
    thread::sleep(Duration::from_millis(150));
    Ok(found == true)
}

fn well_pixel(page: &mut Page, label: &str) -> io::Result<Option<Vec<u8>>> {
    let box_value = page.evaluate(&format!(
        "(()=>{{const row=[...document.querySelectorAll('.dp-right .dp-row')].find(r=>r.firstElementChild?.textContent.trim()==={label});const well=row?.querySelector('input[type=color]');if(!well)return null;const b=well.getBoundingClientRect();if(!b.width||!b.height)return null;return {{x:Math.round(b.x+b.width*0.78),y:Math.round(b.y+b.height*0.62)}}}})()",
        label = json!(label)
    ))?;
    let (Some(x), Some(y)) = (box_value["x"].as_f64(), box_value["y"].as_f64()) else {
        return Ok(None);
    };
    let shot = page.command(
        "Page.captureScreenshot",
        json!({"format":"png","clip":{"x":x,"y":y,"width":1,"height":1,"scale":1}}),
    )?;
    let b64 = shot["data"].as_str().unwrap_or("");
    let rgb = page.evaluate(&format!(
        "(async()=>{{const img=new Image();img.src='data:image/png;base64,{}';await img.decode();const c=document.createElement('canvas');c.width=c.height=1;const g=c.getContext('2d');g.drawImage(img,0,0);return [...g.getImageData(0,0,1,1).data.slice(0,3)]}})()",
        b64
    ))?;
    Ok(rgb.as_array().map(|a| {
        a.iter()
            .filter_map(|v| v.as_u64().map(|n| n as u8))
            .collect()
    }))
}

fn hex(value: &str) -> Vec<u8> {
    [1, 3, 5]
        .iter()
        .filter_map(|i| u8::from_str_radix(&value[*i..*i + 2], 16).ok())
        .collect()
}

fn near(a: &Option<Vec<u8>>, b: &[u8], tol: i32) -> bool {
    a.as_ref().is_some_and(|px| {
        px.len() == b.len()
            && px
                .iter()
                .zip(b.iter())
                .all(|(x, y)| (*x as i32 - *y as i32).abs() <= tol)
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-panel-context-browser"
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

    // 1 · per column type
    println!("\n1 · a dataset column shows only the fields its type uses");
    {
        let mut page = open_page(&browser, &url, "light")?;
        let cols = page.evaluate("window.bento.doc.sheets[0].columns.map(c=>({name:c.name,type:c.type,formula:!!c.formula}))")?;
        let mut saw_numeric = 0usize;
        let mut saw_plain = 0usize;
        if let Some(columns) = cols.as_array() {
            for (ci, c) in columns.iter().enumerate() {
                let name = c["name"].as_str().unwrap_or("");
                let ctype = c["type"].as_str().unwrap_or("");
                let formula = c["formula"] == true;
                select(&mut page, 1, ci)?;
                let rows = panel_rows(&mut page)?;
                let what = format!(
                    "{name} ({ctype}{})",
                    if formula { ", computed" } else { "" }
                );
                let numeric = matches!(ctype, "number" | "money" | "percent");
                if numeric {
                    saw_numeric += 1
                } else {
                    saw_plain += 1
                }
                check(
                    &mut results,
                    if numeric {
                        count(&rows, "Number format") == 1
                    } else {
                        !has(&rows, "Number format")
                    },
                    format!(
                        "{what}: Number format {}",
                        if numeric { "shown once" } else { "absent" }
                    ),
                );
                check(
                    &mut results,
                    !has(&rows, "Format") && !has(&rows, "Shows as") && !has(&rows, "Pattern"),
                    format!("{what}: no separate Format / Pattern / Shows as control"),
                );
                let bad: Vec<String> = rows
                    .iter()
                    .filter(|r| {
                        r["placeholder"].as_str().is_some_and(|s| {
                            s.contains('£') || s.contains("#,##0") || s.contains('*')
                        })
                    })
                    .map(|r| format!("{} \"{}\"", r["label"], r["placeholder"]))
                    .collect();
                check(
                    &mut results,
                    bad.is_empty(),
                    format!(
                        "{what}: no field shows a money, pattern or formula placeholder{}",
                        if bad.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", bad.join(", "))
                        }
                    ),
                );
                check(
                    &mut results,
                    if numeric {
                        has(&rows, "Total")
                    } else {
                        !has(&rows, "Total")
                    },
                    format!("{what}: Total {}", if numeric { "shown" } else { "absent" }),
                );
                check(
                    &mut results,
                    if formula {
                        has(&rows, "Formula")
                    } else {
                        !has(&rows, "Formula")
                    },
                    format!(
                        "{what}: Formula {}",
                        if formula { "shown" } else { "absent" }
                    ),
                );
            }
        }
        check(
            &mut results,
            saw_numeric >= 4 && saw_plain >= 5,
            format!(
                "the fixture covered every type ({saw_numeric} number-typed, {saw_plain} other)"
            ),
        );
        let errors = exceptions(&mut page);
        eq(&mut results, json!(errors), json!([]), "no page errors");
        page.command("Page.close", json!({}))?;
    }

    // 2 · one number-format control
    println!("\n2 · one number-format control, on both kinds of sheet");
    {
        let mut page = open_page(&browser, &url, "light")?;
        let value_col = page
            .evaluate("window.bento.doc.sheets[0].columns.findIndex(c=>c.id==='value')")?
            .as_u64()
            .unwrap_or(0) as usize;
        select(&mut page, 1, value_col)?;
        let rows = panel_rows(&mut page)?;
        check(
            &mut results,
            has(&rows, "Apply to"),
            "a dataset cell offers Apply to (this column / these cells)",
        );
        let wrote = choose_in(&mut page, "Apply to", "cells")?
            && choose_in(&mut page, "Number format", "percent")?;
        let after = page.evaluate("(()=>{const sh=window.bento.doc.sheets[0];const over=Object.entries(sh.cells??{}).find(([k])=>k.startsWith('value:'));return {over:over?.[1]?.format,col:sh.columns.find(c=>c.id==='value').format}})()")?;
        check(
            &mut results,
            wrote && after["over"].as_str().is_some_and(|s| s.ends_with('%')) && after["col"] == "£#,##0",
            format!("\"These cells\" + Percent writes the cell override ({}) and leaves the column at £#,##0 ({})", after["over"], after["col"]),
        );

        click_expr(&mut page, "[...document.querySelectorAll('[role=tab]')].find(e=>e.textContent.includes('Scratch'))", 1)?;
        thread::sleep(Duration::from_millis(300));
        select(&mut page, 8, 1)?;
        let rows = panel_rows(&mut page)?;
        check(
            &mut results,
            count(&rows, "Number format") == 1,
            "a spreadsheet cell shows ONE Number format select",
        );
        check(
            &mut results,
            !has(&rows, "Format") && !has(&rows, "Shows as") && !has(&rows, "Pattern"),
            "and no Format row, no Shows as box, no Pattern field beside it",
        );
        let sample =
            page.evaluate("document.querySelector('.dp-right .dc-sample')?.textContent??null")?;
        check(
            &mut results,
            sample == "£100,000",
            format!("a live sample prints the cell with its format ({sample})"),
        );

        let custom = choose_in(&mut page, "Number format", "custom")?;
        let rows = panel_rows(&mut page)?;
        check(
            &mut results,
            custom && has(&rows, "Pattern"),
            "choosing Custom… reveals the Pattern field",
        );
        let focused = page.evaluate(
            "document.activeElement?.closest('.dp-row')?.firstElementChild?.textContent",
        )?;
        check(
            &mut results,
            focused == "Pattern",
            "and puts the cursor in it",
        );
        if custom {
            page.command("Input.insertText", json!({"text":"0.0 \"kg\""}))?;
            for kind in ["keyDown", "keyUp"] {
                page.command("Input.dispatchKeyEvent", json!({"type":kind,"key":"Enter","code":"Enter","windowsVirtualKeyCode":13,"nativeVirtualKeyCode":13,"modifiers":0}))?;
            }
            thread::sleep(Duration::from_millis(200));
        }
        let fmt = page.evaluate("window.bento.doc.sheets[1].cells.B9?.format")?;
        check(
            &mut results,
            fmt == "0.0 \"kg\"",
            format!("the typed pattern lands in the file ({fmt})"),
        );
        let rows = panel_rows(&mut page)?;
        check(
            &mut results,
            rows.iter()
                .any(|r| r["label"] == "Number format" && r["value"] == "custom")
                && has(&rows, "Pattern"),
            "a pattern no preset spells reopens on Custom…, with its field",
        );
        let _ = choose_in(&mut page, "Number format", "number");
        let rows = panel_rows(&mut page)?;
        check(
            &mut results,
            !has(&rows, "Pattern") && has(&rows, "Decimals"),
            "a preset hides the Pattern field again and shows its own options",
        );

        select(&mut page, 29, 3)?;
        let timed = choose_in(&mut page, "Number format", "time")?;
        let d30 = page.evaluate("window.bento.doc.sheets[1].cells.D30")?;
        check(
            &mut results,
            timed && d30["v"] == "14:30" && d30["format"] == "hh:mm",
            format!("Time reads \"2:30 pm\" as 14:30 ({d30})"),
        );
        let errors = exceptions(&mut page);
        eq(&mut results, json!(errors), json!([]), "no page errors");
        page.command("Page.close", json!({}))?;
    }

    // 3 + 4 · wells and checkboxes
    for scheme in ["light", "dark"] {
        println!("\n3 · an unset colour well reads unset ({scheme})");
        let mut page = open_page(&browser, &url, scheme)?;
        let field = page.evaluate("(()=>{const p=document.createElement('div');p.style.color=getComputedStyle(document.documentElement).getPropertyValue('--field');document.body.appendChild(p);const m=getComputedStyle(p).color.match(/\\d+/g).slice(0,3).map(Number);p.remove();return m})()")?;
        let field_rgb: Vec<u8> = field
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_u64().map(|n| n as u8))
                    .collect()
            })
            .unwrap_or_default();
        select(&mut page, 1, 0)?;
        for (label, fallback) in [("Text colour", "#1e2a3a"), ("Background", "#fff3cd")] {
            let px = well_pixel(&mut page, label)?;
            let ok = near(&px, &field_rgb, 10)
                && (near(&Some(field_rgb.clone()), &hex(fallback), 30)
                    || !near(&px, &hex(fallback), 30));
            check(&mut results, ok, format!("{label} with nothing set paints the field's own fill ({:?}), not the {fallback} fallback", px));
        }
        click_expr(&mut page, "[...document.querySelectorAll('[role=tab]')].find(e=>e.textContent.includes('Scratch'))", 1)?;
        thread::sleep(Duration::from_millis(300));
        select(&mut page, 9, 1)?;
        let bg = well_pixel(&mut page, "Background")?;
        check(
            &mut results,
            near(&bg, &hex("#fff4d6"), 10),
            format!("a SET background paints its colour ({bg:?}) — the sampler is awake"),
        );
        select(&mut page, 0, 3)?;
        let ink = well_pixel(&mut page, "Text colour")?;
        check(
            &mut results,
            near(&ink, &hex("#5b6b80"), 10),
            format!("a SET text colour paints its colour ({ink:?})"),
        );

        println!("\n4 · checkboxes are bare ({scheme})");
        let boxes = page.evaluate("[...document.querySelectorAll('.dp-right input[type=checkbox]')].filter(e=>e.offsetParent).map(e=>{const r=e.getBoundingClientRect();return [Math.round(r.width),Math.round(r.height)]})")?;
        let count = boxes.as_array().map(|a| a.len()).unwrap_or(0);
        check(
            &mut results,
            count >= 4,
            format!("the panel shows checkboxes to measure ({count})"),
        );
        let dims = boxes
            .as_array()
            .map(|a| {
                let mut seen = std::collections::BTreeSet::new();
                for b in a {
                    if let (Some(w), Some(h)) = (b[0].as_i64(), b[1].as_i64()) {
                        seen.insert(format!("{w}×{h}"));
                    }
                }
                seen.into_iter().collect::<Vec<_>>().join(", ")
            })
            .unwrap_or_default();
        check(
            &mut results,
            boxes.as_array().is_some_and(|a| {
                a.iter().all(|b| {
                    b[0].as_i64().is_some_and(|w| w <= 18) && b[1].as_i64().is_some_and(|h| h <= 18)
                })
            }),
            format!("every checkbox is a bare box, not a full-width field ({dims})"),
        );
        let _ = exceptions(&mut page);
        page.command("Page.close", json!({}))?;
    }

    // 5 · money carries, grouping is per column
    println!("\n5 · a formula over Money is Money; a column never mixes grouping");
    {
        let mut page = open_page(&browser, &url, "light")?;
        let col_text = |page: &mut Page, ci: usize| -> io::Result<Vec<String>> {
            let vals = page.evaluate(&format!(
                "(()=>{{const ci={ci};return [...document.querySelectorAll('.dg-row')].filter(r=>r.dataset.rid&&r.querySelector('.dg-cell:not(.dg-gutter)')).map(r=>r.querySelectorAll('.dg-cell:not(.dg-gutter)')[ci]?.textContent.trim()??'').filter(Boolean)}})()"
            ))?;
            Ok(vals
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default())
        };
        let big_re = regex::Regex::new(r"\d{4,}|\d,\d{3}").map_err(invalid)?;
        let four_re = regex::Regex::new(r"\d{4}").map_err(invalid)?;
        let mixed = |vals: &[String]| -> bool {
            let big: Vec<&str> = vals
                .iter()
                .map(|s| s.as_str())
                .filter(|v| big_re.is_match(v))
                .collect();
            big.iter().any(|v| v.contains(','))
                && big.iter().any(|v| {
                    let stripped: String = v
                        .chars()
                        .filter(|c| c.is_ascii_digit() || *c == ',')
                        .collect();
                    four_re.is_match(&stripped)
                })
        };
        let qty_col = page
            .evaluate("window.bento.doc.sheets[0].columns.findIndex(c=>c.id==='qty')")?
            .as_u64()
            .unwrap_or(0) as usize;
        let qty = col_text(&mut page, qty_col)?;
        check(
            &mut results,
            qty.iter().any(|v| v == "8600" || v == "8,600"),
            format!(
                "the Qty column painted ({})",
                qty.iter().take(3).cloned().collect::<Vec<_>>().join(" / ")
            ),
        );
        check(
            &mut results,
            !mixed(&qty),
            format!(
                "a plain Number column groups all its values or none ({})",
                qty.iter().take(2).cloned().collect::<Vec<_>>().join(" / ")
            ),
        );

        click_selector(&mut page, "[data-act=formula]")?;
        page.wait("!!document.querySelector('.dx-ask')")?;
        let escaped = serde_json::to_string("Value * 2")?;
        let name = serde_json::to_string("Double")?;
        page.evaluate(&format!(
            "(()=>{{const i=document.querySelectorAll('.dx-ask .dx-ask-in');i[0].value={};i[0].dispatchEvent(new Event('input',{{bubbles:true}}));i[1].value={};i[1].dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()",
            escaped, name
        ))?;
        click_selector(&mut page, ".dx-ask-go")?;
        thread::sleep(Duration::from_millis(300));
        let col = page.evaluate("window.bento.doc.sheets[0].columns.find(c=>c.name==='Double')")?;
        check(
            &mut results,
            col["type"] == "money" && col["format"] == "£#,##0",
            format!(
                "`Value * 2` over a £ column is a Money column with its format ({}, {})",
                col["type"], col["format"]
            ),
        );
        let dbl_col = page
            .evaluate("window.bento.doc.sheets[0].columns.findIndex(c=>c.name==='Double')")?
            .as_u64()
            .unwrap_or(0) as usize;
        let dbl = col_text(&mut page, dbl_col)?;
        check(
            &mut results,
            dbl.len() >= 8 && dbl.iter().all(|v| v.starts_with('£')),
            format!(
                "every value prints in £ ({})",
                dbl.iter().take(2).cloned().collect::<Vec<_>>().join(" / ")
            ),
        );
        check(
            &mut results,
            !mixed(&dbl),
            "and the column never prints 8600 beside 24,800",
        );
        let errors = exceptions(&mut page);
        eq(&mut results, json!(errors), json!([]), "no page errors");
        page.command("Page.close", json!({}))?;
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-panel-context-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
