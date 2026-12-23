// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides recovery-off notice browser rig.
//! The original wrapper is pinned; every host message, edit and notice comes
//! from Rust/CDP, without Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-recovery-off-browser.mjs";
const PIN: &str = "0414ff5182b767b279b5554529ff0020bc778130146680d74dc3c9bf572a33b8";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const EDITOR: &str = "slides/src/editor/editor.ts";
const NOTICE: &str =
    "Crash recovery is off for this deck — it’s too large to keep a backup copy. Save often.";
const BOOT: &str = "!!window.bento?.doc && !!document.querySelector('.ed-title')";
const HOST: &str = r#"(refuse)=>{
  window.__bentoHost={ops:['store']};
  window.__sets=0; window.__notices=0;
  const CH='__bento_tray__';
  window.addEventListener('message',(ev)=>{
    const d=ev.data;
    if(!d || d[CH]!==true || d.dir!=='req') return;
    let result={ok:true};
    if(d.op==='store.set' && d.payload?.name==='recovery'){window.__sets++;result=refuse?{ok:false,reason:'too-large'}:{ok:true}}
    if(d.op==='store.get') result={ok:true,bytes:null};
    if(d.op==='store.list') result={ok:true,names:[]};
    window.postMessage({[CH]:true,dir:'res',id:d.id,result},'*');
  });
  new MutationObserver(()=>{
    const tag=document.querySelector('.ed-autosaved');
    if(tag && tag.textContent.startsWith('Crash recovery is off') && tag.dataset.counted!==tag.textContent+tag.className){
      if(tag.classList.contains('show')){window.__notices++;tag.dataset.counted=tag.textContent+tag.className}
    }
  }).observe(document,{subtree:true,childList:true,characterData:true,attributes:true,attributeFilter:['class']});
  return true
}"#;
const FIRST: &str = r#"(()=>{const tag=document.querySelector('.ed-autosaved'),dot=document.querySelector('.ed-dirty');return {text:tag?.textContent??'',shown:!!tag?.classList.contains('show'),sets:window.__sets,notices:window.__notices,dotTitle:dot?.title||dot?.dataset?.hint||''}})()"#;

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
            "slides recovery-off original source changed; review its complete body before updating the pin",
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

fn arrive(browser: &Browser, shell: &str, refuse: bool) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":format!("({HOST})({refuse})")}),
    )?;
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
    page.wait(BOOT)?;
    Ok(page)
}

fn press(page: &mut Page, name: &str, code: &str, vk: u32) -> io::Result<()> {
    for (kind, modifiers) in [("rawKeyDown", 0), ("keyUp", 0)] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":name,"code":code,
                   "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,"modifiers":modifiers}),
        )?;
    }
    Ok(())
}

fn edit(page: &mut Page, value: &str) -> io::Result<()> {
    let ok = page.evaluate(&format!(
        "(()=>{{const s=document.querySelector('.ed-title');if(!s)return false;s.focus();s.value={};s.dispatchEvent(new Event('input',{{bubbles:true}}));s.dispatchEvent(new Event('change',{{bubbles:true}}));s.blur();return true}})()",
        json!(value)
    ))?;
    if ok != true {
        return Err(invalid("title input is missing"));
    }
    press(page, "Tab", "Tab", 9)?;
    thread::sleep(Duration::from_millis(3200));
    Ok(())
}

fn errors(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect()
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

struct Run {
    first: Value,
    held: bool,
    second: Value,
    errors: Vec<String>,
}

fn scenario(browser: &Browser, shell: &str, refuse: bool) -> io::Result<Run> {
    let mut page = arrive(browser, shell, refuse)?;
    edit(&mut page, "First edit")?;
    let first = page.evaluate(FIRST)?;
    thread::sleep(Duration::from_millis(2500));
    let held = page
        .evaluate("!!document.querySelector('.ed-autosaved')?.classList.contains('show')")?
        == true;
    edit(&mut page, "Second edit")?;
    let second = page.evaluate("({sets:window.__sets,notices:window.__notices})")?;
    let errors = errors(&mut page);
    page.command("Page.close", json!({}))?;
    Ok(Run {
        first,
        held,
        second,
        errors,
    })
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-recovery-off-browser"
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

    println!("\na host that refuses the recovery copy\n");
    {
        let r = scenario(&browser, &shell, true)?;
        let sets = r.first["sets"].as_i64().unwrap_or(0);
        check(
            &mut results,
            sets >= 1,
            format!("the editor asked the host to keep a recovery copy ({sets})"),
        );
        let text = r.first["text"].as_str().unwrap_or("");
        check(
            &mut results,
            r.first["shown"] == true && text == NOTICE,
            format!("the save status says recovery is off (\"{text}\")"),
        );
        check(&mut results, r.held, "and holds it long enough to read");
        let dot = r.first["dotTitle"].as_str().unwrap_or("");
        check(
            &mut results,
            !dot.contains("kept in this browser"),
            format!("the unsaved dot no longer claims a backup (\"{dot}\")"),
        );
        let notices = r.second["notices"].as_i64().unwrap_or(-1);
        check(
            &mut results,
            notices == 1,
            format!("said once: a later autosave stays quiet ({notices} notice)"),
        );
        check(
            &mut results,
            r.errors.is_empty(),
            if r.errors.is_empty() {
                "no page errors".to_string()
            } else {
                format!("no page errors: {}", r.errors.join("; "))
            },
        );
    }

    println!("\na host that keeps it (the control)\n");
    {
        let r = scenario(&browser, &shell, false)?;
        let sets = r.first["sets"].as_i64().unwrap_or(0);
        let notices = r.second["notices"].as_i64().unwrap_or(-1);
        let text = r.first["text"].as_str().unwrap_or("");
        check(
            &mut results,
            sets >= 1 && notices == 0 && text != NOTICE,
            format!("no recovery-off message ({notices})"),
        );
    }

    println!("\nnever for a sealed deck (a password or the identity seal)\n");
    {
        let src = fs::read_to_string(root.join(EDITOR))?;
        let fn_body = src
            .find("private noticeRecoveryOff(")
            .map(|at| src[at..].chars().take(700).collect::<String>())
            .unwrap_or_default();
        check(
            &mut results,
            src.contains("onRecoveryOff((docId) => this.noticeRecoveryOff(docId))"),
            "the editor listens to the kernel's onRecoveryOff",
        );
        check(
            &mut results,
            fn_body.contains("if (docId !== this.store.doc.docId || isBodySealed() || this.recoveryOffSaid.has(docId)) return"),
            "the notice refuses a sealed deck, another deck, and a second telling",
        );
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let failed = results.len() - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command":"test-slides-recovery-off-browser",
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
            "{failed} slides recovery-off browser checks failed"
        )));
    }
    println!(
        "slides recovery-off: refused backup is announced once, held, and never for a sealed deck"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_recovery_off_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-recovery-off-browser"));
        assert!(!handles("test-slides-connectors-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(HOST.contains("__bento_tray__"));
        assert!(NOTICE.contains("Crash recovery is off"));
    }
}
