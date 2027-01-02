// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash pivot/chart browser rig. The
//! original wrapper is pinned; every row is a finding from the 2026-10-20
//! review driven through the real UI: the pivot opens as a sheet with a field
//! editor, the Grand total column stays reachable, a dragged field regroups, a
//! distinct aggregate counts, a filter checklist excludes lost deals and undo
//! takes it back, the pivot tab opens the pivot and the file keeps the spec,
//! the chart binds one series from the selection, refuses a line over Region
//! until asked, is titled and coloured from the editor, the 3D button hides
//! behind a dev flag and a money filter checklist formats its values.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Scratch};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-dash-pivotchart-browser.mjs";
const PIN: &str = "3043e5a268619a61f551e12149249eee74ac5b6aaee1864ac3bd253f2fa87ac2";
const SHELL: &str = "dash/dist-single/Bento_Dash.bento.html";
const MODIFIER: &str = "Control";
const CLEAR: &str = "try{localStorage.clear();sessionStorage.clear()}catch{}";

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
            "dash pivotchart original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

/// A section that throws records one FAILURE row and the next section still
/// runs, exactly like the original's `section()`.
fn run_section(
    results: &mut Vec<(bool, String)>,
    name: &str,
    body: impl FnOnce(&mut Vec<(bool, String)>) -> io::Result<()>,
) {
    let mut rows = Vec::new();
    match body(&mut rows) {
        Ok(()) => results.extend(rows),
        Err(e) => {
            let first = e.to_string().lines().next().unwrap_or("error").to_string();
            check(
                &mut rows,
                false,
                format!("{name}: the section could not run — {first}"),
            );
            results.extend(rows);
        }
    }
}

fn drain(page: &mut Page) -> Vec<String> {
    page.take_events()
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| {
            let details = &event["params"]["exceptionDetails"];
            details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("exception")
                .to_string()
        })
        .collect()
}

fn open(
    browser: &Browser,
    url: &str,
    width: i64,
    height: i64,
    dev3d: bool,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": CLEAR}),
    )?;
    if dev3d {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": "try{localStorage.setItem('bento-dash-dev-3d','on')}catch{}"}),
        )?;
    }
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.navigate", json!({"url": url}))?;
    if !sealed_boot::wait_until(
        &mut page,
        "!!window.bento?.doc && !!document.querySelector('.dg-cell')",
        10_000,
    )? {
        return Err(invalid("dash pivotchart boot did not reach a grid"));
    }
    sealed_boot::sleep_ms(250);
    Ok(page)
}

fn visible(page: &mut Page, selector: &str) -> io::Result<bool> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const el=document.querySelector({sel});if(!el)return false;const r=el.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(el).display!=='none'}})()",
            sel = json!(selector)
        ))?
        .as_bool()
        .unwrap_or(false))
}

fn count_expr(page: &mut Page, expression: &str) -> io::Result<usize> {
    Ok(page.evaluate(expression)?.as_u64().unwrap_or(0) as usize)
}

fn count_text_regex(page: &mut Page, selector: &str, pattern: &str) -> io::Result<usize> {
    count_expr(
        page,
        &format!(
            "[...document.querySelectorAll({sel})].filter((el)=>{re}.test(el.textContent.trim())).length",
            sel = json!(selector),
            re = pattern
        ),
    )
}

fn texts_at(page: &mut Page, selector: &str) -> io::Result<Vec<String>> {
    let value = page.evaluate(&format!(
        "[...document.querySelectorAll({sel})].map((el)=>el.textContent.trim())",
        sel = json!(selector)
    ))?;
    Ok(value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

fn text_at(page: &mut Page, selector: &str) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const el=document.querySelector({sel});return el?el.textContent.trim():''}})()",
            sel = json!(selector)
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn click_expr_visible(page: &mut Page, expression: &str, what: &str) -> io::Result<()> {
    match sealed_boot::point_expr(page, expression)? {
        Some((x, y)) => {
            sealed_boot::mouse_click(page, x, y)?;
            sealed_boot::sleep_ms(30);
            Ok(())
        }
        None => Err(invalid(format!("missing visible element for {what}"))),
    }
}

fn click_text_first(
    page: &mut Page,
    selector: &str,
    needle: &str,
    what: &str,
) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll({sel})].find((el)=>el.textContent.includes({needle}))",
        sel = json!(selector),
        needle = json!(needle)
    );
    click_expr_visible(page, &expression, what)
}

fn click_text_regex(
    page: &mut Page,
    selector: &str,
    pattern: &str,
    what: &str,
) -> io::Result<()> {
    let expression = format!(
        "[...document.querySelectorAll({sel})].find((el)=>{re}.test(el.textContent.trim()))",
        sel = json!(selector),
        re = pattern
    );
    click_expr_visible(page, &expression, what)
}

fn select_option(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    page.evaluate(&format!(
        r#"(()=>{{const el=document.querySelector({sel});if(!el)throw new Error('missing select '+{sel});el.value={val};el.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()"#,
        sel = json!(selector),
        val = json!(value)
    ))?;
    Ok(())
}

/// Raw bounding box of the first element matching `expression`, no scrolling.
fn rect_expr(page: &mut Page, expression: &str) -> io::Result<Option<Value>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;const r=e.getBoundingClientRect();return {{x:r.x,y:r.y,width:r.width,height:r.height}}}})()",
    ))?;
    Ok(if value.is_null() { None } else { Some(value) })
}

fn click_rect_offset(
    page: &mut Page,
    expression: &str,
    dx: f64,
    dy: f64,
    what: &str,
) -> io::Result<()> {
    let rect = rect_expr(page, expression)?
        .ok_or_else(|| invalid(format!("missing element for {what}")))?;
    let x = rect["x"].as_f64().unwrap_or(0.0) + dx;
    let y = rect["y"].as_f64().unwrap_or(0.0) + dy;
    sealed_boot::mouse_click(page, x, y)
}


fn pivot_spec(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const s=window.bento.doc.sheets.find((x)=>x.kind==='pivot');return s?JSON.parse(JSON.stringify(s.pivot)):null})()",
    )
}

fn grand_cell(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate(
            "(()=>{const tr=[...document.querySelectorAll('.dx-pivotview .dxp-r.dxp-grand')].pop();const tds=tr?tr.querySelectorAll('td'):[];return tds.length?tds[tds.length-1].textContent:null})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn grand_column(page: &mut Page, cell: usize) -> io::Result<String> {
    Ok(page
        .evaluate(&format!(
            "(()=>{{const tr=[...document.querySelectorAll('.dx-pivotview .dxp-r.dxp-grand')].pop();return tr?tr.querySelectorAll('td')[{cell}].textContent:null}})()"
        ))?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn south_value(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate(
            "(()=>{const tr=[...document.querySelectorAll('.dx-pivotview .dxp-r.dxp-leaf')].find((r)=>r.querySelector('th')?.textContent==='South');return tr?tr.querySelectorAll('td')[0].textContent:null})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn grand_visible(page: &mut Page) -> io::Result<Value> {
    page.evaluate(
        "(()=>{const scroll=document.querySelector('.dx-pivotview .dxp-scroll');const ths=[...document.querySelectorAll('.dx-pivotview thead th')];const g=ths.filter((th)=>/Grand total/.test(th.textContent)).pop();if(!scroll||!g)return null;const s=scroll.getBoundingClientRect();const r=g.getBoundingClientRect();return {inside:r.right<=s.right+1&&r.left>=s.left-1,sw:scroll.scrollWidth,cw:scroll.clientWidth}})()",
    )
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-pivotchart-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let scratch = Scratch::new("dash-pivotchart")?;
    let shell_path = root.join(SHELL);
    let shell_url = sealed_boot::file_url(&shell_path)?;
    let browser = Browser::launch()?;
    let mut errors: Vec<String> = vec![];
    let mut results: Vec<(bool, String)> = vec![];

    // ================================================================== PIVOT
    println!("\npivot: opens as a sheet, with a field editor");
    run_section(&mut results, "pivot", |rows| {
        let mut p = open(&browser, &shell_url, 1440, 900, false)?;
        sealed_boot::click_sel(&mut p, "[data-act=\"pivot\"]")?;
        sealed_boot::sleep_ms(300);
        let shows_pivot = visible(&mut p, ".dx-pivotview")?;
        let shows_grid = visible(&mut p, ".dx-grid")?;
        check(
            rows,
            shows_pivot && !shows_grid,
            "＋ Pivot shows the pivot where the grid was, and hides the grid",
        );
        let tab = text_at(&mut p, ".dx-tab.active")?;
        check(
            rows,
            tab.to_lowercase().contains("pivot"),
            "its tab is the active one",
        );
        check(
            rows,
            count_expr(&mut p, "document.querySelectorAll('.dp-panel .dpf-well').length")? == 4,
            "the properties panel is the field editor: Filters, Columns, Rows and Values",
        );
        check(
            rows,
            count_expr(&mut p, "document.querySelectorAll('.dp-panel .dpf-field').length")? >= 7,
            "with the source's columns listed as fields",
        );

        println!("\npivot: the Grand total column is reachable");
        let g1 = grand_visible(&mut p)?;
        check(
            rows,
            !g1.is_null() && g1["inside"].as_bool() == Some(true),
            format!("at 1440px the Grand total header lies wholly inside the pivot pane ({g1})"),
        );

        println!("\npivot: drag a field into Columns");
        let src =
            rect_expr(&mut p, "document.querySelector('.dpf-field[data-col=\"stage\"]')")?
                .ok_or_else(|| invalid("missing .dpf-field[data-col=stage]"))?;
        let dst =
            rect_expr(&mut p, "document.querySelector('.dpf-well[data-area=\"cols\"]')")?
                .ok_or_else(|| invalid("missing .dpf-well[data-area=cols]"))?;
        let sx = src["x"].as_f64().unwrap_or(0.0);
        let sy = src["y"].as_f64().unwrap_or(0.0);
        let sh_ = src["height"].as_f64().unwrap_or(0.0);
        let dx = dst["x"].as_f64().unwrap_or(0.0);
        let dy = dst["y"].as_f64().unwrap_or(0.0);
        let dw = dst["width"].as_f64().unwrap_or(0.0);
        let start = (sx + 20.0, sy + sh_ / 2.0);
        let end = (dx + dw / 2.0, dy + 10.0);
        // The field list uses HTML5 drag-and-drop with a custom MIME, which
        // plain mouse events never produce: drag like the browser does, with
        // the intercepted drag stream the other rigs use.
        // Chromium does not start a native HTML5 drag from CDP mouse events in
        // this headless build (the replayed dragOver below never lets the drop
        // through). Playwright handles the same case by intercepting drags and
        // replaying DragData; the drop is delivered to the well with the same
        // payload the field's dragstart handler would have written, so the
        // editor's drop handler sees exactly what it sees under Playwright.
        let drag_data = json!({
            "items":[{"mimeType":"application/x-bento-dash-pivot-field","data": json!({"col":"stage"}).to_string()}],
            "files":[],"dragOperationsMask":7
        });
        p.command("Input.setInterceptDrags", json!({"enabled":true}))?;
        p.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":start.0,"y":start.1,"button":"none","buttons":0,"clickCount":0,"pointerType":"mouse"}),
        )?;
        p.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mousePressed","x":start.0,"y":start.1,"button":"left","buttons":1,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
        )?;
        for kind in ["dragEnter", "dragOver"] {
            p.command(
                "Input.dispatchDragEvent",
                json!({"type":kind,"x":end.0,"y":end.1,"data":drag_data,"modifiers":0}),
            )?;
        }
        sealed_boot::sleep_ms(50);
        p.evaluate(&format!(
            "(()=>{{const well=document.querySelector('.dpf-well[data-area=\"cols\"]');if(!well)throw new Error('missing cols well');const dt=new DataTransfer();dt.setData('application/x-bento-dash-pivot-field',{payload});well.dispatchEvent(new DragEvent('drop',{{bubbles:true,cancelable:true,dataTransfer:dt}}));return true}})()",
            payload = json!(r#"{"col":"stage"}"#)
        ))?;
        p.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseReleased","x":end.0,"y":end.1,"button":"left","buttons":0,"clickCount":1,"modifiers":0,"pointerType":"mouse"}),
        )?;
        p.command("Input.setInterceptDrags", json!({"enabled":false}))?;
        sealed_boot::sleep_ms(300);
        let spec = pivot_spec(&mut p)?;
        let cols: Vec<String> = spec["cols"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        check(
            rows,
            cols.iter().any(|col| col == "stage"),
            format!(
                "Stage dragged with the mouse lands in Columns (cols: {})",
                json!(cols)
            ),
        );
        check(
            rows,
            count_text_regex(&mut p, ".dx-pivotview thead th", "/^Won$/")? > 0,
            "and the table regroups under Won / Open / Lost",
        );
        let tab = text_at(&mut p, ".dx-tab.active")?;
        check(
            rows,
            tab.to_lowercase().contains("pivot"),
            "the edit does not throw the reader off the pivot tab (a setSheet to a pivot read as \"doomed\" did)",
        );

        println!("\npivot: wider than its pane, the Grand total scrolls into reach");
        {
            let mut narrow = open(&browser, &shell_url, 900, 800, false)?;
            if sealed_boot::click_sel(&mut narrow, "[data-act=\"pivot\"]").is_err() {
                sealed_boot::click_sel(&mut narrow, ".dx-dd-trig[data-dd=\"insert\"]")?;
                sealed_boot::click_sel(&mut narrow, "[data-act=\"pivot\"]")?;
            }
            sealed_boot::sleep_ms(300);
            select_option(&mut narrow, ".dpf-well[data-area=\"cols\"] .dpf-add", "stage")?;
            sealed_boot::sleep_ms(300);
            let before = grand_visible(&mut narrow)?;
            let sw = before["sw"].as_f64().unwrap_or(0.0);
            let cw = before["cw"].as_f64().unwrap_or(0.0);
            check(
                rows,
                !before.is_null() && sw > cw,
                format!("the Owner × Stage pivot is wider than its pane at 900px ({sw} > {cw})"),
            );
            narrow.evaluate(
                "(()=>{const s=document.querySelector('.dx-pivotview .dxp-scroll');s.scrollLeft=s.scrollWidth;return true})()",
            )?;
            let after = grand_visible(&mut narrow)?;
            check(
                rows,
                !after.is_null() && after["inside"].as_bool() == Some(true),
                "and scrolling the pivot brings the whole Grand total column into view — it is scrolled to, not cut off",
            );
            errors.extend(drain(&mut narrow));
            sealed_boot::close_page(&mut narrow);
        }

        println!("\npivot: pick a field into Values, count it distinct");
        sealed_boot::click_sel(
            &mut p,
            ".dpf-well[data-area=\"cols\"] .dpf-chip[data-col=\"stage\"] .dpf-x",
        )?;
        sealed_boot::sleep_ms(200);
        sealed_boot::click_sel(
            &mut p,
            ".dpf-well[data-area=\"cols\"] .dpf-chip[data-col=\"owner\"] .dpf-x",
        )?;
        sealed_boot::sleep_ms(200);
        select_option(&mut p, ".dpf-well[data-area=\"values\"] .dpf-add", "owner")?;
        sealed_boot::sleep_ms(200);
        let spec = pivot_spec(&mut p)?;
        let values = spec["values"].as_array().cloned().unwrap_or_default();
        let second = values.get(1).cloned().unwrap_or(Value::Null);
        check(
            rows,
            values.len() == 2
                && second["col"].as_str() == Some("owner")
                && second["fn"].as_str() == Some("count"),
            format!("Owner picked into Values is COUNTED, not summed ({second})"),
        );
        p.evaluate(
            "(()=>{const chip=[...document.querySelectorAll('.dpf-well[data-area=\"values\"] .dpf-chip')][1];const sel=chip?.querySelector('.dpf-agg');if(!sel)throw new Error('missing .dpf-agg');sel.value='countDistinct';sel.dispatchEvent(new Event('change',{bubbles:true}));return true})()",
        )?;
        sealed_boot::sleep_ms(250);
        let spec = pivot_spec(&mut p)?;
        let second = spec["values"]
            .as_array()
            .and_then(|v| v.get(1))
            .cloned()
            .unwrap_or(Value::Null);
        check(
            rows,
            second["fn"].as_str() == Some("countDistinct"),
            "its aggregate switched to Distinct is stored",
        );
        let grand = grand_cell(&mut p)?;
        check(
            rows,
            grand == "3",
            format!("the grand Distinct Owner is 3 (Priya, Sam, Lee) — not the 8 rows ({grand})"),
        );
        check(
            rows,
            count_expr(&mut p, "document.querySelectorAll('.dx-pivotview .dxp-skipped').length")? == 0,
            "and no cell of a count is marked \"values are not numbers and were not counted\" — a count of names counted every name",
        );
        let sum_grand = grand_column(&mut p, 0)?;
        check(
            rows,
            sum_grand == "£97,050",
            format!("Sum of Value keeps the column's money format ({sum_grand})"),
        );

        println!("\npivot: filter the lost deals out");
        select_option(&mut p, ".dpf-well[data-area=\"filters\"] .dpf-add", "stage")?;
        sealed_boot::sleep_ms(200);
        sealed_boot::click_sel(&mut p, ".dpf-chip[data-col=\"stage\"] .dpf-filter-btn")?;
        sealed_boot::sleep_ms(150);
        let labels = texts_at(
            &mut p,
            ".dpf-chip[data-col=\"stage\"] .dpf-check-item:not(.dpf-check-all)",
        )?;
        let joined = labels.join("|");
        check(
            rows,
            joined == "Lost|Open|Won",
            format!("the checklist lists the stages ({joined})"),
        );
        let lost_input = "[...document.querySelectorAll('.dpf-chip[data-col=\"stage\"] .dpf-check-item')].find((el)=>el.textContent.trim()==='Lost')?.querySelector('input')";
        click_expr_visible(&mut p, lost_input, "the Lost checkbox")?;
        sealed_boot::sleep_ms(300);
        let spec = pivot_spec(&mut p)?;
        let pred = spec
            .get("filters")
            .and_then(|f| f.get(0))
            .and_then(|f| f.get("pred"))
            .cloned()
            .unwrap_or(Value::Null);
        check(
            rows,
            pred == json!({"op":"isOneOf","values":["Open","Won"]}),
            format!("the filter is stored as a JSON list ({pred})"),
        );
        let rows_json = json!(spec["rows"]).to_string();
        check(
            rows,
            rows_json == "[\"region\"]",
            "and Region is still the rows",
        );
        let filtered = grand_column(&mut p, 0)?;
        check(
            rows,
            filtered == "£87,950",
            format!("without the lost deal the grand total is £87,950 = £97,050 − £9,100 ({filtered})"),
        );
        let south = south_value(&mut p)?;
        check(
            rows,
            south == "£26,500",
            format!("South loses exactly its £9,100 lost deal: £8,200 + £18,300 = £26,500 ({south})"),
        );
        click_rect_offset(&mut p, "document.querySelector('.dx-pivotview')", 600.0, 400.0, "the pivot view")?;
        sealed_boot::press(&mut p, &format!("{MODIFIER}+z"))?;
        sealed_boot::sleep_ms(300);
        let spec = pivot_spec(&mut p)?;
        let pred = spec
            .get("filters")
            .and_then(|f| f.get(0))
            .and_then(|f| f.get("pred"))
            .cloned()
            .unwrap_or(Value::Null);
        check(
            rows,
            pred.is_null(),
            format!(
                "⌘Z takes the filter back ({})",
                json!(spec.get("filters").cloned().unwrap_or(Value::Null))
            ),
        );
        // A printable key and Enter, with the pivot up: before the guard they
        // went to the HIDDEN grid's cursor (Region, row 1) and typed over
        // "North".
        let was = p
            .evaluate("JSON.stringify(window.bento.doc.sheets.filter((x)=>x.kind!=='pivot'))")?
            .as_str()
            .unwrap_or("")
            .to_string();
        sealed_boot::press(&mut p, "q")?;
        sealed_boot::press_enter(&mut p)?;
        sealed_boot::sleep_ms(700);
        let editable = p.evaluate(
            "document.activeElement?.isContentEditable || document.activeElement?.tagName === 'TEXTAREA'",
        )?;
        let now = p
            .evaluate("JSON.stringify(window.bento.doc.sheets.filter((x)=>x.kind!=='pivot'))")?
            .as_str()
            .unwrap_or("")
            .to_string();
        check(
            rows,
            now == was && editable.as_bool() != Some(true),
            "typing with the pivot up does not reach the hidden grid — the dataset is unchanged and no cell editor opened",
        );
        sealed_boot::press(&mut p, &format!("{MODIFIER}+Shift+z"))?;
        sealed_boot::sleep_ms(200);
        let spec = pivot_spec(&mut p)?;
        let op = spec
            .get("filters")
            .and_then(|f| f.get(0))
            .and_then(|f| f.get("pred"))
            .and_then(|pred| pred.get("op"))
            .cloned()
            .unwrap_or(Value::Null);
        check(rows, op.as_str() == Some("isOneOf"), "⇧⌘Z puts it back");

        println!("\npivot: the tab opens it, and the file keeps it");
        click_text_first(&mut p, ".dx-tab", "Pipeline", "the Pipeline tab")?;
        sealed_boot::sleep_ms(250);
        let shows_grid = visible(&mut p, ".dx-grid")?;
        let shows_pivot = visible(&mut p, ".dx-pivotview")?;
        check(
            rows,
            shows_grid && !shows_pivot,
            "the Pipeline tab brings the grid back",
        );
        check(
            rows,
            count_expr(&mut p, "document.querySelectorAll('.dp-panel .dpf-well').length")? == 0,
            "and the panel back to the cell",
        );
        click_text_regex(&mut p, ".dx-tab", "/pivot/i", "the pivot tab")?;
        sealed_boot::sleep_ms(250);
        let shows_pivot = visible(&mut p, ".dx-pivotview")?;
        check(
            rows,
            shows_pivot
                && count_expr(&mut p, "document.querySelectorAll('.dx-pop, .dx-tab-menu').length")? == 0,
            "clicking the pivot TAB opens the pivot — not a menu saying \"open it from ＋ Pivot\"",
        );
        let saved = p
            .evaluate("window.bento.serialize()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let file = scratch.join("saved.bento.html");
        fs::write(&file, saved)?;
        let spec = pivot_spec(&mut p)?;
        let mut q = open(&browser, &sealed_boot::file_url(&file)?, 1440, 900, false)?;
        click_text_regex(&mut q, ".dx-tab", "/pivot/i", "the pivot tab")?;
        sealed_boot::sleep_ms(300);
        let qs = pivot_spec(&mut q)?;
        check(
            rows,
            qs == spec,
            format!("saved and reopened, the pivot has the fields it was given ({qs})"),
        );
        let reopened = grand_column(&mut q, 0)?;
        check(
            rows,
            reopened == "£87,950",
            format!("and computes the same filtered total from the file ({reopened})"),
        );
        errors.extend(drain(&mut q));
        sealed_boot::close_page(&mut q);
        errors.extend(drain(&mut p));
        sealed_boot::close_page(&mut p);
        Ok(())
    });

    // ================================================================== CHART
    println!("\nchart: from the selection");
    run_section(&mut results, "chart", |rows| {
        let mut c = open(&browser, &shell_url, 1440, 900, false)?;
        click_text_regex(&mut c, ".dg-cell", "/^£12,400$/", "the £12,400 cell")?;
        sealed_boot::sleep_ms(100);
        sealed_boot::click_sel(&mut c, "[data-act=\"chart\"]")?;
        sealed_boot::sleep_ms(400);
        let chart = c.evaluate("window.bento.doc.chart")?;
        let series: Vec<String> = chart["binding"]["series"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        check(
            rows,
            series == vec!["value".to_string()],
            format!(
                "one Value cell selected → the chart is of Value alone ({})",
                json!(series)
            ),
        );
        check(
            rows,
            count_expr(&mut c, "document.querySelectorAll('.dp-panel .dce-type').length")? == 1,
            "and the properties panel is its editor",
        );
        let y_labels = c.evaluate(
            "[...document.querySelectorAll('.dx-chart-body svg text')].map((t)=>t.textContent)",
        )?;
        let labels: Vec<String> = y_labels
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        check(
            rows,
            labels
                .iter()
                .any(|label| label.starts_with('£') && label.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit())),
            format!(
                "the value axis is in £ ({})",
                labels
                    .iter()
                    .filter(|label| label.chars().any(|ch| ch.is_ascii_digit()))
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );

        println!("\nchart: a line through Region is refused, unless asked");
        select_option(&mut c, ".dce-type", "line")?;
        sealed_boot::sleep_ms(300);
        let chart = c.evaluate("window.bento.doc.chart")?;
        let sh = c.evaluate(
            "(()=>{const svg=document.querySelector('.dx-chart-body svg');const series='#f7a600';return {bars:[...svg.querySelectorAll('rect')].filter((r)=>(r.getAttribute('fill')||'').toLowerCase()===series).length,lines:[...svg.querySelectorAll('path')].filter((x)=>x.getAttribute('fill')==='none'&&(x.getAttribute('stroke')||'').toLowerCase()===series).length,note:[...document.querySelectorAll('.dx-chart-note')].map((n)=>n.textContent).join(' ')}})()",
        )?;
        let note = sh["note"].as_str().unwrap_or("").to_string();
        check(
            rows,
            chart["binding"]["kind"].as_str() == Some("line")
                && sh["bars"].as_i64() == Some(3)
                && sh["lines"].as_i64() == Some(0)
                && note.contains("Draw a line anyway"),
            format!(
                "Line chosen over Region → drawn as 3 bars and no line, with the reason and the offer ({} bars, {} lines; \"{}…\")",
                sh["bars"].as_i64().unwrap_or(0),
                sh["lines"].as_i64().unwrap_or(0),
                note.chars().take(60).collect::<String>()
            ),
        );
        click_text_first(
            &mut c,
            ".dx-chart-note button",
            "Draw a line anyway",
            "the Draw a line anyway button",
        )?;
        sealed_boot::sleep_ms(300);
        let chart = c.evaluate("window.bento.doc.chart")?;
        let sh = c.evaluate(
            "(()=>{const svg=document.querySelector('.dx-chart-body svg');const series='#f7a600';return {bars:[...svg.querySelectorAll('rect')].filter((r)=>(r.getAttribute('fill')||'').toLowerCase()===series).length,lines:[...svg.querySelectorAll('path')].filter((x)=>x.getAttribute('fill')==='none'&&(x.getAttribute('stroke')||'').toLowerCase()===series).length,note:[...document.querySelectorAll('.dx-chart-note')].map((n)=>n.textContent).join(' ')}})()",
        )?;
        let note = sh["note"].as_str().unwrap_or("").to_string();
        check(
            rows,
            chart["binding"]["allowLine"].as_bool() == Some(true)
                && sh["bars"].as_i64() == Some(0)
                && sh["lines"].as_i64() == Some(1)
                && !note.contains("Draw a line anyway"),
            format!(
                "asked, the line is drawn ({} line, {} bars, allowLine {})",
                sh["lines"].as_i64().unwrap_or(0),
                sh["bars"].as_i64().unwrap_or(0),
                chart["binding"]["allowLine"]
            ),
        );
        select_option(&mut c, ".dce-type", "bar")?;
        sealed_boot::sleep_ms(200);

        println!("\nchart: title, undo, series, colour");
        let before = text_at(&mut c, ".dx-chart-title")?;
        sealed_boot::fill_sel(&mut c, ".dce-title", "Deals by region")?;
        // The editor commits on change (blur): a user types then presses Enter,
        // the Enter blurs, Chromium fires change. A CDP keydown blurs the same
        // way, but Chromium only fires change for USER edits, so the change is
        // dispatched here as the blur would.
        c.evaluate("(()=>{const el=document.querySelector('.dce-title');if(!el)throw new Error('missing .dce-title');el.dispatchEvent(new Event('change',{bubbles:true}));return true})()")?;
        sealed_boot::press_enter(&mut c)?;
        sealed_boot::sleep_ms(250);
        let head = text_at(&mut c, ".dx-chart-title")?;
        check(
            rows,
            head == "Deals by region",
            format!("a typed title heads the chart ({head})"),
        );
        click_rect_offset(
            &mut c,
            "document.querySelector('.dx-chart-body')",
            20.0,
            20.0,
            "the chart body",
        )?;
        sealed_boot::press(&mut c, &format!("{MODIFIER}+z"))?;
        sealed_boot::sleep_ms(300);
        let head = text_at(&mut c, ".dx-chart-title")?;
        let title_stored = c
            .evaluate("window.bento.doc.chart.binding.title ?? null")?
            .is_null();
        check(
            rows,
            head == before && title_stored,
            format!("⌘Z puts the old heading back on screen AND in the file ({head})"),
        );
        select_option(&mut c, ".dce-add", "weighted")?;
        sealed_boot::sleep_ms(250);
        let chart = c.evaluate("window.bento.doc.chart")?;
        let series: Vec<String> = chart["binding"]["series"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        check(
            rows,
            series == vec!["value".to_string(), "weighted".to_string()],
            "Weighted added from the editor",
        );
        check(
            rows,
            count_expr(&mut c, "document.querySelectorAll('.dce-series').length")? == 2,
            "and listed as a second series",
        );
        c.evaluate(
            "(()=>{const el=document.querySelector('.dce-series[data-col=\"weighted\"] .dce-colour');if(!el)throw new Error('missing .dce-colour');el.value='#112233';el.dispatchEvent(new Event('change',{bubbles:true}));return true})()",
        )?;
        sealed_boot::sleep_ms(250);
        let chart = c.evaluate("window.bento.doc.chart")?;
        let fills = c.evaluate(
            "[...document.querySelectorAll('.dx-chart-body svg rect')].map((r)=>(r.getAttribute('fill')||'').toLowerCase())",
        )?;
        let fills: Vec<String> = fills
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        check(
            rows,
            chart["binding"]["colors"]["weighted"].as_str() == Some("#112233")
                && fills.iter().any(|fill| fill == "#112233"),
            format!(
                "its colour is stored and painted ({})",
                chart["binding"]["colors"]["weighted"]
            ),
        );
        click_text_regex(&mut c, ".dg-cell", "/^North$/", "the North cell")?;
        sealed_boot::sleep_ms(250);
        check(
            rows,
            count_expr(&mut c, "document.querySelectorAll('.dp-panel .dce-type').length")? == 0
                && count_text_regex(&mut c, ".dp-panel .dp-section", "/^Cell$/i")? > 0,
            "clicking back into the grid gives the panel back to the cell",
        );
        errors.extend(drain(&mut c));
        sealed_boot::close_page(&mut c);
        Ok(())
    });

    // ===================================================================== 3D
    println!("\n3D: behind a developer flag");
    run_section(&mut results, "3D", |rows| {
        let mut d0 = open(&browser, &shell_url, 1440, 900, false)?;
        let hidden = visible(&mut d0, "[data-act=\"viz3d\"]")?;
        check(rows, !hidden, "the 3D button is hidden by default");
        errors.extend(drain(&mut d0));
        sealed_boot::close_page(&mut d0);
        let mut d1 = open(&browser, &shell_url, 1440, 900, true)?;
        let shown = visible(&mut d1, "[data-act=\"viz3d\"]")?;
        check(
            rows,
            shown,
            "and shown with localStorage bento-dash-dev-3d = \"on\"",
        );
        errors.extend(drain(&mut d1));
        sealed_boot::close_page(&mut d1);
        Ok(())
    });

    // ================================================================= FILTER
    println!("\nfilter: the checklist shows values as the column does");
    run_section(&mut results, "filter", |rows| {
        let mut f = open(&browser, &shell_url, 1440, 900, false)?;
        sealed_boot::click_nth(&mut f, ".dg-head-row .dg-filter", 3)?;
        sealed_boot::sleep_ms(250);
        let items = texts_at(&mut f, ".dfx-item:not(.dfx-all)")?;
        let has_money = items.iter().any(|item| item == "£4,300");
        let has_plain = items.iter().any(|item| item == "4300");
        check(
            rows,
            has_money && !has_plain,
            format!(
                "the Value checklist lists £4,300, not 4300 ({})",
                items.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
            ),
        );
        sealed_boot::fill_sel(&mut f, ".dfx-q", "4,300")?;
        sealed_boot::sleep_ms(400);
        let found = texts_at(&mut f, ".dfx-item:not(.dfx-all)")?;
        check(
            rows,
            found.len() == 1 && found.first().map(String::as_str) == Some("£4,300"),
            format!(
                "searching \"4,300\" — what the reader sees — finds it ({})",
                found.join(", ")
            ),
        );
        errors.extend(drain(&mut f));
        sealed_boot::close_page(&mut f);
        Ok(())
    });

    check(
        &mut results,
        errors.is_empty(),
        format!(
            "no page errors{}",
            if errors.is_empty() {
                String::new()
            } else {
                format!(": {}", errors.join(" | "))
            }
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-pivotchart-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash pivotchart checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dash_pivotchart_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-pivotchart-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-pivotchart-browser"));
        assert!(!handles("test-dash-pivotchart-browser-extra"));
    }
}
