// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides rounded-table browser rig. The
//! original wrapper is pinned; all measurements come from the real editor
//! through Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-table-radius-browser.mjs";
const PIN: &str = "6a553eea231d4f8ff30265132253b6c73927ed69e867eb520e1bc3e073127ccf";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";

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
            "slides table-radius original source changed; review its complete body before updating the pin",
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

fn rows(count: usize) -> Value {
    json!((0..count)
        .map(|i| json!({"cells":[
            {"html":format!("Row {}", i + 1)},
            {"html":(i * 10).to_string()}
        ]}))
        .collect::<Vec<_>>())
}

fn table(id: &str, x: u32, height: u32, count: usize, radius: u32) -> Value {
    json!({
        "id":id, "type":"table", "x":x, "y":60, "w":300, "h":height,
        "rotation":0, "opacity":1, "columns":[{"w":1},{"w":1}], "header":false,
        "rows":rows(count),
        "style":{"fontSize":16,"cellPadX":10,"cellPadY":8,"borderWidth":1,
                 "borderColor":"#ccc","radius":radius,"headerBg":"#eee"}
    })
}

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-stage-scale')")?;

    let elements = json!([
        table("over", 60, 90, 9, 14),
        table("fits", 420, 400, 3, 14),
        table("plain", 780, 400, 3, 0)
    ]);
    let mut expression = String::from("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s1',background:'#ffffff',elements:");
    expression.push_str(&elements.to_string());
    expression.push_str("}];return !!window.bento.loadDoc(JSON.stringify(d))})()");
    if page.evaluate(&expression)? != true {
        return Err(invalid(
            "slides table-radius rig could not load its document",
        ));
    }
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn look(page: &mut Page, id: &str) -> io::Result<Value> {
    let mut expression = String::from("(()=>{const i=");
    expression.push_str(&json!(id).to_string());
    expression.push_str(
        r#";const node=document.querySelector(`.ed-stage-scale [data-el-id="${i}"]`);
        const wrap=node.querySelector('.bento-table-wrap'),table=node.querySelector('.bento-table');
        const rows=[...table.querySelectorAll('tr')];
        const last=rows.at(-1).getBoundingClientRect(),box=node.getBoundingClientRect();
        const w=wrap.getBoundingClientRect(),t=table.getBoundingClientRect();
        const hit=document.elementFromPoint(last.left+last.width/4,last.top+last.height/2);
        return {boxH:Math.round(box.height),tableH:Math.round(t.height),
                wrapBottom:Math.round(w.bottom),lastBottom:Math.round(last.bottom),
                lastHit:!!hit&&rows.at(-1).contains(hit),
                radius:getComputedStyle(wrap).borderTopLeftRadius,
                bottomRadius:getComputedStyle(wrap).borderBottomLeftRadius,
                rowHs:rows.map(r=>Math.round(r.getBoundingClientRect().height))}})()"#,
    );
    page.evaluate(&expression)
}

fn number(value: &Value, field: &str) -> i64 {
    value[field].as_i64().unwrap_or(0)
}

fn heights(value: &Value) -> Vec<i64> {
    value["rowHs"]
        .as_array()
        .map(|values| values.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

fn text(value: &Value, field: &str) -> String {
    value[field].as_str().unwrap_or("").to_string()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    let over = look(page, "over")?;
    check(
        &mut results,
        number(&over, "tableH") > number(&over, "boxH"),
        format!(
            "its rows are taller than the box ({} > {}) — the case #494 is about",
            number(&over, "tableH"),
            number(&over, "boxH")
        ),
    );
    check(
        &mut results,
        over["lastHit"] == true,
        "its last row is on screen: the point at its centre hits that row, not whatever lies beneath".into(),
    );
    check(
        &mut results,
        number(&over, "wrapBottom") >= number(&over, "lastBottom") - 1,
        format!(
            "no wrapper ends above the last row (wrapper bottom {}, row bottom {})",
            number(&over, "wrapBottom"),
            number(&over, "lastBottom")
        ),
    );
    let radius = text(&over, "radius");
    let bottom_radius = text(&over, "bottomRadius");
    check(
        &mut results,
        radius != "0px" && bottom_radius != "0px",
        format!("its corners are still rounded, the bottom ones on the real bottom ({radius})"),
    );

    let fits = look(page, "fits")?;
    check(
        &mut results,
        (number(&fits, "tableH") - number(&fits, "boxH")).abs() <= 1,
        format!(
            "it still fills its box ({} of {})",
            number(&fits, "tableH"),
            number(&fits, "boxH")
        ),
    );
    let fit_heights = heights(&fits);
    let sum: i64 = fit_heights.iter().sum();
    let spread = fit_heights.iter().copied().max().unwrap_or(0)
        - fit_heights.iter().copied().min().unwrap_or(0);
    let fit_text = fit_heights
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join("/");
    check(
        &mut results,
        (sum - number(&fits, "boxH")).abs() <= 3 && spread <= 1,
        format!(
            "its rows are stretched to share the height, as before ({fit_text} = {} of {})",
            sum,
            number(&fits, "boxH")
        ),
    );

    let plain = look(page, "plain")?;
    check(
        &mut results,
        (number(&plain, "tableH") - number(&plain, "boxH")).abs() <= 1
            && text(&plain, "radius") == "0px",
        format!(
            "fills its box, square corners ({} of {})",
            number(&plain, "tableH"),
            number(&plain, "boxH")
        ),
    );
    let plain_heights = heights(&plain);
    let plain_text = plain_heights
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join("/");
    check(
        &mut results,
        plain_heights == fit_heights,
        format!("same row heights as the rounded one ({plain_text})"),
    );

    let errors: Vec<Value> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| json!(event["params"]["exceptionDetails"].to_string()))
        .collect();
    let detail = errors
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("; ");
    check(
        &mut results,
        errors.is_empty(),
        if detail.is_empty() {
            "no page errors".into()
        } else {
            format!("no page errors: {detail}")
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-table-radius-browser"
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
    let mut page = arrive(&browser, &shell)?;
    let results = run_scenarios(&mut page)?;
    page.command("Page.close", json!({}))?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-table-radius-browser",
                "shell":shell,
                "shell_sha256":shell_hash,
                "original_source_sha256":PIN,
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
            "{failed} slides table-radius browser checks failed"
        )));
    }
    println!("slides rounded tables: overflowing rows stay hit-testable, corners stay round, fitted tables unchanged");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_table_radius_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-table-radius-browser"));
        assert!(!handles("test-slides-backslash-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(rows(3).as_array().unwrap().len(), 3);
    }
}
