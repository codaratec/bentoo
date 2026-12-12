// SPDX-License-Identifier: MIT
//! Native counterpart of the two Playwright save-browser wrappers. The
//! original wrapper and its shared helper are pinned; the behaviour is driven
//! through the already-owned CDP browser, not Playwright or Node.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path, thread, time::Duration};

const SPACES_WRAPPER: &str = "scripts/test-spaces-save-browser.mjs";
const SLIDES_WRAPPER: &str = "scripts/test-slides-save-browser.mjs";
const HELPER: &str = "scripts/lib/savequeue-browser.mjs";
const SPACES_PIN: &str = "beb79b2cd7848434978000c158a2b938a6f1dfcb349f4b815670d3406cda03a1";
const SLIDES_PIN: &str = "37ff973a38686e0d746039b080cc80eac66ca795f1eb16c1b4b11382dd2f61b4";
const HELPER_PIN: &str = "45bba992af5248ee6bfc4ad3cdb76f13a0beff25aedbca67e3cddba9b8d5254a";

const INIT_SCRIPT: &str = r#"(() => {
  window.testWrites = []; window.testActive = 0; window.testMaxActive = 0;
  window.testReleases = []; window.testBlock = true;
  const handle = { name: 'queue-test.bento.html', async createWritable() {
    window.testActive++; window.testMaxActive = Math.max(window.testMaxActive, window.testActive);
    return { async write(blob) {
      const html = await blob.text();
      const match = html.match(/<script\b[^>]*id="bento-doc"[^>]*>([\s\S]*?)<\/script>/i);
      window.testWrites.push(JSON.parse(match[1]));
      if (window.testBlock) await new Promise(resolve => window.testReleases.push(resolve));
    }, async close() { window.testActive-- } };
  } };
  window.showSaveFilePicker = async () => handle;
})();"#;

#[derive(Clone, Copy)]
struct App {
    name: &'static str,
    shell: &'static str,
    title: &'static str,
    dirty: &'static str,
    pin: &'static str,
}

const APPS: &[App] = &[
    App {
        name: "spaces",
        shell: "spaces/dist-single/Bento_Spaces.bento.html",
        title: ".sp-doctitle",
        dirty: ".sp-dirty.sp-on",
        pin: SPACES_PIN,
    },
    App {
        name: "slides",
        shell: "slides/dist-single/Bento_Slides.bento.html",
        title: ".ed-title",
        dirty: ".ed-dirty.on",
        pin: SLIDES_PIN,
    },
];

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

fn approve(root: &Path, app: &App) -> io::Result<(String, String)> {
    let wrapper = normalized_hash(&root.join(match app.name {
        "spaces" => SPACES_WRAPPER,
        _ => SLIDES_WRAPPER,
    }))?;
    if wrapper != app.pin {
        return Err(invalid(format!(
            "{} wrapper source changed; review the complete original before updating its pin",
            app.name
        )));
    }
    let helper = normalized_hash(&root.join(HELPER))?;
    if helper != HELPER_PIN {
        return Err(invalid(
            "savequeue browser helper changed; review the complete original before updating its pin",
        ));
    }
    let shell = root.join(app.shell).canonicalize().map_err(|_| {
        invalid(format!(
            "{} packaged shell is missing; build it with bentoo build --app {} before running this rig",
            app.name, app.name
        ))
    })?;
    let shell_hash = format!("{:x}", Sha256::digest(fs::read(&shell)?));
    Ok((shell.to_string_lossy().into_owned(), shell_hash))
}

fn expect_true(value: Value, message: &str) -> io::Result<()> {
    if value == json!(true) {
        Ok(())
    } else {
        Err(invalid(format!(
            "unexpected browser result for {message}: {value}"
        )))
    }
}

fn fill_title(page: &mut Page, selector: &str, text: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const el=document.querySelector({selector});if(!el)throw Error('missing title field');el.focus();if('value' in el)el.value={text};else el.textContent={text};el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));el.blur();return true}})()",
        selector = json!(selector),
        text = json!(text)
    );
    expect_true(page.evaluate(&expression)?, "title edit")
}

fn ctrl_s(page: &mut Page) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type": kind,
            "modifiers": 2,
            "windowsVirtualKeyCode": 83,
            "nativeVirtualKeyCode": 83,
            "key": "s",
            "code": "KeyS"
        });
        if kind == "keyDown" {
            params["text"] = json!("s");
            params["unmodifiedText"] = json!("s");
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn exceptions(page: &mut Page) -> io::Result<Vec<String>> {
    Ok(page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect())
}

fn run_app(browser: &Browser, root: &Path, app: &App) -> io::Result<Value> {
    let (shell, shell_hash) = approve(root, app)?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": INIT_SCRIPT}),
    )?;
    // Page::page installs the WebSocket denial; this enables the same HTTP(S)
    // request abort as Playwright's context.route(/^https?:/, abort).
    page.command(
        "Fetch.enable",
        json!({"patterns":[
            {"urlPattern":"http://*","requestStage":"Request"},
            {"urlPattern":"https://*","requestStage":"Request"}
        ]}),
    )?;
    let url =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    page.command("Page.navigate", json!({"url": url.as_str()}))?;
    page.wait("Boolean(window.bento && window.bento.doc)")?;

    fill_title(&mut page, app.title, "First saved revision")?;
    ctrl_s(&mut page)?;
    page.wait("window.testWrites.length===1")?;
    fill_title(&mut page, app.title, "Second saved revision")?;
    ctrl_s(&mut page)?;
    thread::sleep(Duration::from_millis(2800));
    expect_true(
        page.evaluate("window.testWrites.length===1")?,
        "writes do not overlap",
    )?;
    expect_true(
        page.evaluate("(()=>{const r=window.testReleases.shift();if(!r)throw Error('no queued write');r();return true})()")?,
        "release first write",
    )?;
    page.wait("window.testWrites.length===2")?;
    expect_true(
        page.evaluate(&format!(
            "Boolean(document.querySelector({}))",
            json!(app.dirty)
        ))?,
        "older save leaves new edits dirty",
    )?;
    let titles = page.evaluate("JSON.stringify(window.testWrites.slice(0,2).map(d=>d.title))")?;
    let expected = serde_json::to_string(&["First saved revision", "Second saved revision"])
        .map_err(invalid)?;
    if titles != json!(expected) {
        return Err(invalid(format!("saved titles differ: {titles}")));
    }
    expect_true(
        page.evaluate("(()=>{window.testBlock=false;window.testReleases.splice(0).forEach(r=>r());return true})()")?,
        "release remaining writes",
    )?;
    page.wait("window.testActive===0")?;
    page.wait(&format!(
        "document.querySelector({})===null",
        json!(app.dirty)
    ))?;
    expect_true(
        page.evaluate("window.testMaxActive===1")?,
        "serializes manual and automatic writes",
    )?;
    let errors = exceptions(&mut page)?;
    if !errors.is_empty() {
        return Err(invalid(format!("runtime errors: {}", errors.join("; "))));
    }
    println!(
        "{}: packaged UI preserves in-flight snapshot, serializes writes and acknowledges only current revision",
        app.name
    );
    Ok(json!({
        "app": app.name,
        "shell": shell,
        "shell_sha256": shell_hash,
        "original_wrapper_sha256": app.pin,
        "helper_sha256": HELPER_PIN,
        "checks": 7,
        "result": "passed"
    }))
}

pub fn handles(command: &str) -> bool {
    command == "test-save-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut selected = Vec::new();
    let mut machine = false;
    let mut at = 1;
    while at < args.len() {
        match args[at].as_str() {
            "--all" => selected.extend(APPS.iter().copied()),
            "--app" => {
                at += 1;
                let name = args.get(at).ok_or_else(|| invalid("--app needs a name"))?;
                selected.push(
                    *APPS
                        .iter()
                        .find(|app| app.name == name)
                        .ok_or_else(|| invalid(format!("unknown app: {name}")))?,
                );
            }
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
        at += 1;
    }
    if selected.is_empty() {
        selected.extend(APPS.iter().copied());
    }
    let browser = Browser::launch()?;
    let mut reports = Vec::new();
    for app in selected {
        reports.push(run_app(&browser, root, &app)?);
    }
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"command":"test-save-browser","results":reports}))
                .map_err(invalid)?
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_save_browser_pins_the_complete_originals() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(handles("test-save-browser"), true);
        assert_eq!(handles("test-scripts"), false);
        assert_eq!(APPS.len(), 2);
        assert_eq!(APPS[0].name, "spaces");
        assert_eq!(APPS[1].name, "slides");
        assert_eq!(
            normalized_hash(&root.join(SPACES_WRAPPER)).unwrap(),
            SPACES_PIN
        );
        assert_eq!(
            normalized_hash(&root.join(SLIDES_WRAPPER)).unwrap(),
            SLIDES_PIN
        );
        assert_eq!(normalized_hash(&root.join(HELPER)).unwrap(), HELPER_PIN);
        assert!(INIT_SCRIPT.contains("showSaveFilePicker"));
        assert!(INIT_SCRIPT.contains("testMaxActive"));
    }
}
