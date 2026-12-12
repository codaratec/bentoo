// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides sidebar drop-to-end browser rig.
//! The original wrapper is pinned; drags are real page-local DragEvents with a
//! shared DataTransfer, driven from Rust/CDP without Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-slides-sidebar-drop-end-browser.mjs";
const PIN: &str = "f437a9beef9b58b7c6f71019de0ce9b1778c916a716d24eae2b828b17d91ad84";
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
            "slides sidebar drop-end original source changed; review its complete body before updating the pin",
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
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-thumb')")?;
    Ok(page)
}

fn load(page: &mut Page) -> io::Result<()> {
    let expression = r#"(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));
        const mk=(id,extra={})=>({id,background:'#fff',elements:[],...extra});
        d.slides=[mk('A'),mk('A-state',{stateOf:'A'}),mk('B'),mk('C')];
        return !!window.bento.loadDoc(JSON.stringify(d))})()"#;
    if page.evaluate(expression)? != true {
        return Err(invalid(
            "slides sidebar drop-end rig could not load its document",
        ));
    }
    page.wait("document.querySelectorAll('.ed-thumb').length===4")
}

fn order(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("window.bento.doc.slides.map(s=>s.id).join(',')")?;
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| invalid("slides document has no slide order"))
}

/// The sidebar places a drop by pointer position: the upper quarter of a thumb
/// lands before it, while a button or gap at its centre lands last.
fn drag(page: &mut Page, from: usize, target: Value, kind: &str) -> io::Result<Value> {
    let mut expression = String::from("(([from,target,kind])=>{");
    expression.push_str(
        r#"const dt=new DataTransfer();
        const src=document.querySelectorAll('.ed-thumb')[from];
        src.dispatchEvent(new DragEvent('dragstart',{bubbles:true,cancelable:true,dataTransfer:dt}));
        if(kind!=='text/bento-slide'){dt.clearData();dt.setData(kind,'x')}
        const t=typeof target==='number'?document.querySelectorAll('.ed-thumb')[target]:document.querySelector(target);
        if(!t)throw Error('Missing drag target');
        const r=t.getBoundingClientRect();
        const xy={clientX:r.left+r.width/2,clientY:typeof target==='number'?r.top+r.height/4:r.top+r.height/2};
        const over=new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:dt,...xy});
        t.dispatchEvent(over);
        const drop=new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt,...xy});
        t.dispatchEvent(drop);
        return {overClaimed:over.defaultPrevented}})("#,
    );
    expression.push_str(&json!([from, target, kind]).to_string());
    expression.push(')');
    page.evaluate(&expression)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(page: &mut Page) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    load(page)?;
    let current = order(page)?;
    check(
        &mut results,
        current == "A,A-state,B,C",
        format!("fixture: A (with a state), B, C ({current})"),
    );

    drag(page, 0, json!(3), "text/bento-slide")?;
    let current = order(page)?;
    check(
        &mut results,
        current == "B,A,A-state,C",
        format!("control: a drop on a thumb still moves the block ({current})"),
    );

    load(page)?;
    let gaps = page.evaluate("document.querySelectorAll('#x,.ed-insertgap').length")?;
    let gap_count = gaps.as_u64().unwrap_or(0);
    check(
        &mut results,
        gap_count >= 4,
        format!("the list has insert gaps ({gap_count})"),
    );
    let claimed = drag(page, 0, json!(".ed-add-slide"), "text/bento-slide")?;
    check(
        &mut results,
        claimed["overClaimed"] == true,
        "dragover on the New slide button accepts a slide drag (no stop cursor)".into(),
    );
    let current = order(page)?;
    check(
        &mut results,
        current == "B,C,A,A-state",
        format!(
            "dropping on the New slide button lands the slide last, state kept with it ({current})"
        ),
    );

    load(page)?;
    let gap_selector = page.evaluate(
        r#"(()=>{const g=[...document.querySelectorAll('.ed-insertgap')];g.at(-1).id='endgap';return '#endgap'})()"#,
    )?;
    let gap_selector = gap_selector
        .as_str()
        .ok_or_else(|| invalid("the end gap has no selector"))?;
    let claimed = drag(page, 2, json!(gap_selector), "text/bento-slide")?;
    check(
        &mut results,
        claimed["overClaimed"] == true,
        "dragover on the gap after the last thumbnail accepts a slide drag".into(),
    );
    let current = order(page)?;
    check(
        &mut results,
        current == "A,A-state,C,B",
        format!("dropping on the end gap lands the slide last ({current})"),
    );

    load(page)?;
    let refused = drag(page, 0, json!(".ed-add-slide"), "text/plain")?;
    let current = order(page)?;
    check(
        &mut results,
        refused["overClaimed"] == false && current == "A,A-state,B,C",
        format!("a non-slide drag over the button is left alone ({current})"),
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
            format!("no page errors ({detail})")
        },
    );
    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-sidebar-drop-end-browser"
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
                "command":"test-slides-sidebar-drop-end-browser",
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
            "{failed} slides sidebar drop-end browser checks failed"
        )));
    }
    println!("slides sidebar drop-to-end: state blocks stay together on button and end-gap drops");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_sidebar_drop_end_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-sidebar-drop-end-browser"));
        assert!(!handles("test-slides-table-radius-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
    }
}
