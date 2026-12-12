// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides audience-gate browser rig. The
//! original wrapper is pinned; every assertion is driven through the real
//! editor with Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::Browser;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-audience-gate-browser.mjs";
const PIN: &str = "0ba649095fff0b8ce04142878bf41305368552a5f190d68fd30839074f481124";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const WRITE_ACTIONS: &[&str] = &["Invite to edit…", "Go live", "Reset access…"];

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
            "slides audience-gate original source changed; review its complete body before updating the pin",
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

fn copies() -> Value {
    let base = json!({"v":2,"on":false,"room":"wROOM","key":"room-key","owner":"OWNERPUB"});
    let mut copies = serde_json::Map::new();
    let mut audience = base.clone();
    audience["key"] = json!("show-key");
    audience["role"] = json!("audience");
    audience["invite"] = json!({"pub":"INVPUB","priv":"INVPRIV","role":"audience","sig":"SIG"});
    copies.insert("audience".into(), audience);

    let mut reader = base.clone();
    reader["role"] = json!("reader");
    copies.insert("reader".into(), reader);

    let mut future = base.clone();
    future["role"] = json!("some-later-role");
    future["invite"] = json!({"pub":"INVPUB","priv":"INVPRIV","role":"writer","sig":"SIG"});
    copies.insert("future".into(), future);

    copies.insert("owner".into(), json!({"v":2,"on":false,"room":"wROOM","key":"room-key","owner":"OWNERPUB","ownerPriv":"OWNERPRIV"}));

    let mut writer = base;
    writer["role"] = json!("writer");
    writer["invite"] = json!({"pub":"INVPUB","priv":"INVPRIV","role":"writer","sig":"SIG"});
    copies.insert("writer".into(), writer);
    Value::Object(copies)
}

fn arrive(browser: &Browser, shell: &str, kind: &str, route: &str) -> io::Result<Value> {
    let mut page = browser.page()?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":720,"deviceScaleFactor":1,"mobile":false}),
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
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-btn-share')")?;

    let collab = copies();
    let collab = collab[kind].clone();
    let mut expression = String::from("(async()=>{const collab=");
    expression.push_str(&collab.to_string());
    expression.push_str(";const route=");
    expression.push_str(&json!(route).to_string());
    expression.push_str(
        r#";const d=JSON.parse(JSON.stringify(window.bento.doc));d.collab=collab;if(route==='loadDoc'){window.bento.loadDoc(JSON.stringify(d));return true}const html=`<!doctype html><html><body><script type="application/bento+json" id="bento-doc">${JSON.stringify(d).replace(/</g,'\\u003c')}<`+`/script></body></html>`;const dt=new DataTransfer();dt.items.add(new File([html],'copy.bento.html',{type:'text/html'}));const target=document.querySelector('.ed-canvas-wrap')??document.body;target.dispatchEvent(new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:dt}));target.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt}));await new Promise(r=>setTimeout(r,600));return true})()"#,
    );
    page.evaluate(&expression)?;
    thread::sleep(Duration::from_millis(300));

    let result = page.evaluate(
        r#"(()=>{const btn=document.querySelector('.ed-btn-share');btn.click();const pop=document.querySelector('.ed-share-pop');const actions=[...pop.querySelectorAll('.ed-share-btn')].map(b=>b.getAttribute('aria-label')??b.textContent.trim());const me=pop.querySelector('.ed-share-me')?.textContent??'';btn.click();return {role:window.bento.doc.collab?.role,actions,me,locked:document.body.classList.contains('ed-reader'),banners:document.querySelectorAll('.ed-reader-banner').length}})()"#,
    )?;
    let errors: Vec<Value> = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| json!(event["params"]["exceptionDetails"].to_string()))
        .collect();
    page.command("Page.close", json!({}))?;
    let mut result = result;
    result["errors"] = json!(errors);
    Ok(result)
}

fn actions(result: &Value) -> Vec<String> {
    result["actions"]
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn offers_write(result: &Value) -> bool {
    let found = actions(result);
    WRITE_ACTIONS
        .iter()
        .all(|action| found.iter().any(|a| a == action))
}

fn offers_no_write(result: &Value) -> bool {
    let found = actions(result);
    WRITE_ACTIONS
        .iter()
        .all(|action| !found.iter().any(|a| a == action))
}

fn no_errors(result: &Value) -> bool {
    result["errors"]
        .as_array()
        .is_some_and(|errors| errors.is_empty())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: String) {
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn run_scenarios(browser: &Browser, shell: &str) -> io::Result<Vec<(bool, String)>> {
    let mut results = Vec::new();

    let r = arrive(browser, shell, "audience", "drop")?;
    let found = actions(&r).join(", ");
    check(
        &mut results,
        r["role"] == json!("audience"),
        format!("audience copy arrived in the editor (role {})", r["role"]),
    );
    check(
        &mut results,
        offers_no_write(&r),
        format!(
            "no write actions ({})",
            if found.is_empty() {
                "none".into()
            } else {
                found
            }
        ),
    );
    let me = r["me"].as_str().unwrap_or("");
    check(
        &mut results,
        me.contains("Viewer") && !me.contains("Editor") && !me.contains("Owner"),
        format!("People row says Viewer (\"{me}\")"),
    );
    check(
        &mut results,
        r["locked"] == json!(true) && r["banners"] == json!(1),
        format!("editing is locked, one banner ({})", r["banners"]),
    );
    check(
        &mut results,
        no_errors(&r),
        format!("no page errors ({:?})", r["errors"]),
    );

    let r = arrive(browser, shell, "audience", "loadDoc")?;
    check(
        &mut results,
        r["role"] != json!("audience"),
        format!(
            "pasted audience identity is not adopted (role {})",
            r["role"]
        ),
    );
    check(
        &mut results,
        r["locked"] == json!(false) && r["banners"] == json!(0) && offers_write(&r),
        "open deck stays the open deck: unlocked, its own actions".into(),
    );
    check(
        &mut results,
        no_errors(&r),
        format!("no page errors ({:?})", r["errors"]),
    );

    let r = arrive(browser, shell, "reader", "drop")?;
    check(
        &mut results,
        r["locked"] == json!(true) && offers_no_write(&r),
        format!(
            "reader copy is locked with no write actions (locked {})",
            r["locked"]
        ),
    );

    let r = arrive(browser, shell, "future", "drop")?;
    let found = actions(&r).join(", ");
    check(
        &mut results,
        r["locked"] == json!(true) && offers_no_write(&r),
        format!(
            "unknown role fails closed: locked, no write actions ({})",
            if found.is_empty() {
                "none".into()
            } else {
                found
            }
        ),
    );

    let r = arrive(browser, shell, "owner", "drop")?;
    check(
        &mut results,
        offers_write(&r),
        "owner copy offers every write action".into(),
    );
    check(
        &mut results,
        r["locked"] == json!(false) && r["banners"] == json!(0),
        "owner copy stays editable".into(),
    );
    let me = r["me"].as_str().unwrap_or("");
    check(
        &mut results,
        me.contains("Owner"),
        format!("People row says Owner (\"{me}\")"),
    );

    let r = arrive(browser, shell, "writer", "drop")?;
    check(
        &mut results,
        offers_write(&r),
        "writer copy offers every write action".into(),
    );
    check(
        &mut results,
        r["locked"] == json!(false) && r["banners"] == json!(0),
        "writer copy stays editable".into(),
    );
    let me = r["me"].as_str().unwrap_or("");
    check(
        &mut results,
        me.contains("Editor"),
        format!("People row says Editor (\"{me}\")"),
    );

    Ok(results)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-audience-gate-browser"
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
    let results = run_scenarios(&browser, &shell)?;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-audience-gate-browser",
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
            "{failed} audience-gate browser checks failed"
        )));
    }
    println!("slides audience gate: drop/loadDoc arrival paths, read-only lock and write-action allowlist passed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_audience_gate_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-audience-gate-browser"));
        assert!(!handles("test-save-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert_eq!(WRITE_ACTIONS.len(), 3);
        assert_eq!(copies().as_object().unwrap().len(), 5);
    }
}
