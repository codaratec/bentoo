// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides steady-chrome browser rig. The
//! original wrapper is pinned; hover is a real CDP mouse move and all layout
//! measurements come from the real editor, without Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-steady-chrome-browser.mjs";
const PIN: &str = "860b6f9f750d0cbc780f4cbaf4e0fb73680775e6cfebf8a0cf55cf37b007928e";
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
            "slides steady-chrome original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":"try{localStorage.setItem('bento-slideshow-started','1');localStorage.setItem('bento-side-view','layers');localStorage.setItem('bento-notes-open','1')}catch(e){}"}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-layer')")?;
    thread::sleep(Duration::from_millis(400));
    Ok(page)
}

fn boxes(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate(
        r#"[...document.querySelectorAll('.ed-layer')].filter(r=>r.offsetParent).map(r=>{
            const b=r.getBoundingClientRect(),l=r.querySelector('.ed-layer-label')?.getBoundingClientRect();
            return `${Math.round(b.top)},${Math.round(b.height)},${Math.round(l?.width??0)}`
        }).join(' ')"#,
    )?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("slides layer rows have no geometry"))
}

fn visible_row_centres(page: &mut Page) -> io::Result<Vec<(f64, f64)>> {
    let value = page.evaluate(
        r#"[...document.querySelectorAll('.ed-layer')].filter(r=>r.offsetParent).slice(0,6).map(r=>{
            const b=r.getBoundingClientRect();return {x:b.left+b.width/2,y:b.top+b.height/2}
        })"#,
    )?;
    let rows = value
        .as_array()
        .ok_or_else(|| invalid("slides layer rows are not an array"))?;
    rows.iter()
        .map(|row| {
            let x = row["x"].as_f64();
            let y = row["y"].as_f64();
            match (x, y) {
                (Some(x), Some(y)) => Ok((x, y)),
                _ => Err(invalid("slides layer row has no point")),
            }
        })
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    let rest = boxes(page)?;
    let centres = visible_row_centres(page)?;
    let n = centres.len().min(6);
    let mut moved = 0;
    for (x, y) in centres.iter().take(n) {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":x,"y":y}),
        )?;
        thread::sleep(Duration::from_millis(150));
        if boxes(page)? != rest {
            moved += 1;
        }
    }
    check(
        &mut results,
        n >= 4 && moved == 0,
        format!("hovering {n} rows moves, grows or re-wraps none of them (changed on {moved})"),
    );

    let mut shown_expression = String::from("((i)=>Array.from([...document.querySelectorAll('.ed-layer')].filter(r=>r.offsetParent)[i].querySelectorAll('.ed-layer-act'),a=>getComputedStyle(a).opacity))(");
    shown_expression.push_str(&n.saturating_sub(1).to_string());
    shown_expression.push(')');
    let shown = page.evaluate(&shown_expression)?;
    let opacities = shown
        .as_array()
        .map(|values| {
            values
                .iter()
                .map(|value| value.as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    check(
        &mut results,
        opacities.len() == 2 && opacities.iter().all(|value| value == "1"),
        format!("the hovered row shows its padlock and eye ({opacities:?})"),
    );

    let handles = page.evaluate(
        r#"[...document.querySelectorAll('.ed-panel-toggle')].filter(h=>h.offsetParent).map(h=>{
            const b=h.getBoundingClientRect(),s=h.querySelector('svg')?.getBoundingClientRect();
            return {text:(h.textContent??'').trim(),dir:h.dataset.dir,
                    off:s?Math.max(Math.abs((s.left+s.width/2)-(b.left+b.width/2)),
                                  Math.abs((s.top+s.height/2)-(b.top+b.height/2))):99}
        })"#,
    )?;
    let handles = handles
        .as_array()
        .ok_or_else(|| invalid("panel handles are not an array"))?
        .iter()
        .map(|h| {
            Ok((
                h["text"].as_str().unwrap_or("").to_string(),
                h["dir"].as_str().unwrap_or("").to_string(),
                h["off"]
                    .as_f64()
                    .ok_or_else(|| invalid("handle has no offset"))?,
            ))
        })
        .collect::<io::Result<Vec<_>>>()?;
    check(
        &mut results,
        handles.len() >= 3,
        format!(
            "the two side handles and the notes handle are there ({})",
            handles.len()
        ),
    );
    let worst = handles
        .iter()
        .map(|(_, _, off)| *off)
        .fold(0.0_f64, f64::max);
    check(
        &mut results,
        handles.iter().all(|(text, _, off)| text.is_empty() && *off <= 0.75),
        format!("each is an SVG chevron centred in its pill, no text glyph (worst off-centre {worst:.2}px)"),
    );
    check(
        &mut results,
        handles
            .iter()
            .all(|(_, dir, _)| matches!(dir.as_str(), "left" | "right" | "up" | "down")),
        format!(
            "each points somewhere ({})",
            handles
                .iter()
                .map(|(_, dir, _)| dir.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );

    let shape = |id: &str, x: u32| {
        json!({"id":id,"type":"shape","shape":"rect","x":x,"y":100,"w":100,"h":100,
               "rotation":0,"opacity":1,"fill":"#f00","stroke":"transparent","strokeWidth":0,
               "radius":0,"groupId":"g","groupName":"Pair"})
    };
    let mut expression = String::from("(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));d.slides=[{id:'s',background:'#fff',transition:'none',notes:'',elements:");
    expression.push_str(&json!([shape("a", 100), shape("b", 300)]).to_string());
    expression.push_str("}];return !!window.bento.loadDoc(JSON.stringify(d))})()");
    if page.evaluate(&expression)? != true {
        return Err(invalid("slides steady-chrome rig could not load its group"));
    }
    thread::sleep(Duration::from_millis(300));
    page.evaluate("window.bento.select?.(['a','b']) ?? document.querySelector('.ed-layer-group')?.dispatchEvent(new MouseEvent('click',{bubbles:true}))")?;
    thread::sleep(Duration::from_millis(300));
    let lit = page.evaluate(
        r#"({group:!!document.querySelector('.ed-layer-group.sel'),
            members:document.querySelectorAll('.ed-layer.sel:not(.ed-layer-group)').length,
            tinted:document.querySelectorAll('.ed-layer.in-sel').length})"#,
    )?;
    check(
        &mut results,
        lit["group"] == true && lit["members"] == json!(0),
        format!(
            "the group row is lit and no member row is (members lit: {})",
            lit["members"]
        ),
    );
    check(
        &mut results,
        lit["tinted"] == json!(2),
        format!(
            "its members carry only the faint inside-the-selection tint ({})",
            lit["tinted"]
        ),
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
        .join(" | ");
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
    command == "test-slides-steady-chrome-browser"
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
                "command":"test-slides-steady-chrome-browser",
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
            "{failed} slides steady-chrome browser checks failed"
        )));
    }
    println!("slides steady chrome: rows hold still under hover, SVG handles centre, group selection stays on its row");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_steady_chrome_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-steady-chrome-browser"));
        assert!(!handles("test-slides-sidebar-drop-end-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
