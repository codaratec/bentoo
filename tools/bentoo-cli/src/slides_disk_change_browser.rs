// SPDX-License-Identifier: MIT
//! Native counterpart of the packaged slides disk-change browser rig.
//! The original wrapper is pinned; the OPFS file handle comes through the
//! launchQueue seam, and every assertion runs in Chrome via Rust/CDP without
//! Playwright or a JavaScript host process.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-slides-disk-change-browser.mjs";
const PIN: &str = "5e0d50e494f97c0f8e31e641f2c0412516d5a3f7dd255782d115540e712924eb";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const ORIGIN: &str = "https://disk-change.test";
const FILE: &str = "deck.bento.html";

const LAUNCH_QUEUE: &str = r#"Object.defineProperty(window,'launchQueue',{configurable:true,value:{setConsumer(fn){if(!location.pathname.endsWith('/'+__NAME__))return;navigator.storage.getDirectory().then(root=>root.getFileHandle(__NAME__)).then(h=>fn({files:[h]}))}}});"#;

const HELPERS: &str = r#"(() => {
  const name = __NAME__;
  const fh = async () => (await navigator.storage.getDirectory()).getFileHandle(name);
  window.__flashes = [];
  new MutationObserver(() => {
    const f = document.querySelector('.ed-autosaved.show');
    if (f && window.__flashes.at(-1) !== f.textContent) window.__flashes.push(f.textContent);
    if (!f) window.__flashes.push('');
  }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'], characterData: true });
  window.__rig = {
    async disk() { const f = await (await fh()).getFile(); return { text: await f.text(), at: f.lastModified }; },
    async outside(text) { const w = await (await fh()).createWritable(); await w.write(text); await w.close(); },
    title(text) {
      const m = text.match(/<script[^>]*id="bento-doc"[^>]*>([\s\S]*?)<\/script>/);
      if (!m) return null;
      try { return JSON.parse(m[1]).title ?? JSON.parse(m[1]).format ?? null; } catch { return null; }
    },
    edit(title) { const d = JSON.parse(JSON.stringify(window.bento.doc)); d.title = title; window.bento.loadDoc(JSON.stringify(d)); },
  };
  return true;
})()"#;

const MAKE_DECK: &str = r#"(async (name) => {
  const d = JSON.parse(JSON.stringify(window.bento.doc));
  d.title = 'Opened title';
  window.bento.loadDoc(JSON.stringify(d));
  const html = window.bento.serialize();
  const root = await navigator.storage.getDirectory();
  const h = await root.getFileHandle(name, { create: true });
  const w = await h.createWritable();
  await w.write(html);
  await w.close();
  return html;
})(__NAME__)"#;

const DISK: &str = "(async()=>{const d=await window.__rig.disk();return {...d,title:window.__rig.title(d.text)}})()";

const BANNER: &str = "(()=>{const b=document.querySelector('.ed-disk-changed');return b?{text:b.textContent,load:!!b.querySelector('.ed-disk-load'),keep:!!b.querySelector('.ed-disk-keep')}:null})()";

const ENCRYPT: &str = r#"(async () => {
  const d = await window.__rig.disk();
  const m = d.text.match(/(<script[^>]*id="bento-doc"[^>]*>)([\s\S]*?)(<\/script>)/);
  const doc = JSON.parse(m[2]);
  doc.title = 'Locked outside';
  const salt = crypto.getRandomValues(new Uint8Array(16)), iv = crypto.getRandomValues(new Uint8Array(12));
  const mat = await crypto.subtle.importKey('raw', new TextEncoder().encode('right horse'), 'PBKDF2', false, ['deriveKey']);
  const key = await crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: 1000 }, mat, { name: 'AES-GCM', length: 256 }, false, ['encrypt']);
  const ct = new Uint8Array(await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, new TextEncoder().encode(JSON.stringify(doc))));
  const b64 = (u) => { let s = ''; for (const c of u) s += String.fromCharCode(c); return btoa(s) };
  const env = JSON.stringify({ format: 'bento/enc', v: 1, it: 1000, salt: b64(salt), iv: b64(iv), data: b64(ct) });
  await window.__rig.outside(d.text.replace(m[0], () => m[1] + env + m[3]));
})()"#;

const DECRYPT_TITLE: &str = r#"(async () => {
  const d = await window.__rig.disk();
  const env = JSON.parse(d.text.match(/<script[^>]*id="bento-doc"[^>]*>([\s\S]*?)<\/script>/)[1]);
  const u = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  const mat = await crypto.subtle.importKey('raw', new TextEncoder().encode('right horse'), 'PBKDF2', false, ['deriveKey']);
  const key = await crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt: u(env.salt), iterations: env.it }, mat, { name: 'AES-GCM', length: 256 }, false, ['decrypt']);
  try { return JSON.parse(new TextDecoder().decode(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: u(env.iv) }, key, u(env.data)))).title } catch { return null; }
})()"#;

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

fn approve(root: &Path) -> io::Result<(Vec<u8>, String)> {
    let source_hash = normalized_hash(&root.join(SOURCE))?;
    if source_hash != PIN {
        return Err(invalid(
            "slides disk-change original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL);
    if !shell.is_file() {
        return Err(invalid(
            "slides packaged shell is missing; build it with bentoo build --app slides before running this rig",
        ));
    }
    let bytes = fs::read(&shell)?;
    let hash = format!("{:x}", Sha256::digest(&bytes));
    Ok((bytes, hash))
}

fn navigate(page: &mut Page, url: &str) -> io::Result<()> {
    let nav = page.command("Page.navigate", json!({"url": url}))?;
    if !nav["errorText"].is_null() {
        return Err(invalid(format!("navigation failed: {}", nav["errorText"])));
    }
    Ok(())
}

fn prepared_page(
    browser: &Browser,
    init: &str,
    routes: Vec<(String, Vec<u8>)>,
    auto_dismiss: bool,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    if auto_dismiss {
        page.set_auto_dismiss_dialogs(true);
    }
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": init}),
    )?;
    page.set_mock_routes(
        routes
            .into_iter()
            .map(|(prefix, body)| (prefix, 200, "text/html; charset=utf-8".to_string(), body))
            .collect(),
    )?;
    Ok(page)
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn wait_until(page: &mut Page, expression: &str, ms: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_millis(ms);
    loop {
        if page.evaluate(expression)? == true {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn disk(page: &mut Page) -> io::Result<Value> {
    page.evaluate(DISK)
}

fn edit(page: &mut Page, title: &str) -> io::Result<()> {
    page.evaluate(&format!("window.__rig.edit({})", json!(title)))?;
    Ok(())
}

fn wait_disk_title(page: &mut Page, title: &str, ms: u64) -> io::Result<bool> {
    let until = Instant::now() + Duration::from_millis(ms);
    loop {
        if disk(page)?["title"] == json!(title) {
            return Ok(true);
        }
        if Instant::now() >= until {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(150));
    }
}

fn banner(page: &mut Page) -> io::Result<Value> {
    page.evaluate(BANNER)
}

fn wait_banner(page: &mut Page, want: bool, ms: u64) -> io::Result<bool> {
    let expression = format!(
        "!!document.querySelector('.ed-disk-changed') === {}",
        want
    );
    wait_until(page, &expression, ms)
}

fn flashes(page: &mut Page) -> io::Result<Vec<String>> {
    let value = page.evaluate("window.__flashes.slice()")?;
    Ok(value
        .as_array()
        .map(|array| {
            array
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

fn toast_text(page: &mut Page) -> io::Result<String> {
    let value = page.evaluate("document.querySelector('.ed-toast')?.textContent ?? ''")?;
    Ok(value.as_str().unwrap_or("").to_string())
}

fn dirty(page: &mut Page) -> io::Result<bool> {
    Ok(page.evaluate("!!document.querySelector('.ed-dirty.on')")? == true)
}

fn title(page: &mut Page) -> io::Result<Value> {
    page.evaluate("window.bento.doc.title")
}

fn swap_title(from: &str, to: &str) -> io::Result<String> {
    let from_value = serde_json::to_string(from).map_err(invalid)?;
    let to_value = serde_json::to_string(to).map_err(invalid)?;
    let from_js = serde_json::to_string(&from_value).map_err(invalid)?;
    let to_js = serde_json::to_string(&to_value).map_err(invalid)?;
    Ok(format!("(t) => t.split({from_js}).join({to_js})"))
}

fn outside_swap(page: &mut Page, from: &str, to: &str) -> io::Result<()> {
    let source = swap_title(from, to)?;
    let expression = format!(
        "(async () => {{ const d = await window.__rig.disk(); await window.__rig.outside((0, eval)({})(d.text)); }})()",
        json!(source)
    );
    page.evaluate(&expression)?;
    Ok(())
}

fn click_selector(page: &mut Page, selector: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;e.click();return true}})()",
        json!(selector)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("control {selector} is missing")));
    }
    Ok(())
}

fn fill_selector(page: &mut Page, selector: &str, value: &str) -> io::Result<()> {
    let expression = format!(
        "(()=>{{const i=document.querySelector({});if(!i)return false;i.focus();i.value={};i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",
        json!(selector),
        json!(value)
    );
    if page.evaluate(&expression)? != true {
        return Err(invalid(format!("input {selector} is missing")));
    }
    Ok(())
}

fn press(page: &mut Page, what: &str, results: &mut Vec<(bool, String)>) -> io::Result<()> {
    let exists = format!("!!document.querySelector({})", json!(what));
    let there = wait_until(page, &exists, 3000)?;
    check(results, there, format!("{what} is there to press"));
    if there {
        click_selector(page, what)?;
    }
    Ok(())
}

fn press_control_s(page: &mut Page) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        let mut params = json!({
            "type": kind,
            "key": "s",
            "code": "KeyS",
            "windowsVirtualKeyCode": 83,
            "nativeVirtualKeyCode": 83,
            "modifiers": if kind == "keyUp" { 0 } else { 2 }
        });
        if kind == "keyDown" {
            params["text"] = json!("s");
            params["unmodifiedText"] = json!("s");
        }
        page.command("Input.dispatchKeyEvent", params)?;
    }
    Ok(())
}

fn decrypted_title(page: &mut Page) -> io::Result<Value> {
    page.evaluate(DECRYPT_TITLE)
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-disk-change-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(io::Error::other(format!("unexpected argument: {other}"))),
        }
    }
    let (shell, shell_hash) = approve(root)?;
    let name = json!(FILE).to_string();
    let init = LAUNCH_QUEUE.replace("__NAME__", &name);
    let helpers = HELPERS.replace("__NAME__", &name);
    let make_deck = MAKE_DECK.replace("__NAME__", &name);

    let browser = Browser::launch()?;
    let mut results = Vec::new();

    // The maker page serves the shell, serialises a deck into the OPFS file.
    let mut maker = prepared_page(
        &browser,
        &init,
        vec![(format!("{ORIGIN}/"), shell.clone())],
        false,
    )?;
    navigate(&mut maker, &format!("{ORIGIN}/new.bento.html"))?;
    maker.wait("!!window.bento?.doc && typeof window.bento.loadDoc === 'function'")?;
    let deck_value = maker.evaluate(&make_deck)?;
    let deck_html = deck_value
        .as_str()
        .ok_or_else(|| invalid("serialize returned no deck html"))?
        .to_string();
    maker.command("Page.close", json!({}))?;

    let mut page = prepared_page(
        &browser,
        &init,
        vec![
            (format!("{ORIGIN}/{FILE}"), deck_html.into_bytes()),
            (format!("{ORIGIN}/"), shell.clone()),
        ],
        true,
    )?;
    navigate(&mut page, &format!("{ORIGIN}/{FILE}"))?;
    page.wait("window.bento?.doc?.title === 'Opened title' && !!document.querySelector('.ed-topbar')")?;
    thread::sleep(Duration::from_millis(300));
    page.evaluate(&helpers)?;

    println!("1. auto-save writes through the launched handle");
    edit(&mut page, "Mine one")?;
    let reached = wait_disk_title(&mut page, "Mine one", 7000)?;
    check(
        &mut results,
        reached,
        "an edit reaches the file by auto-save (the handle is held)",
    );
    thread::sleep(Duration::from_millis(200));
    let seen = flashes(&mut page)?;
    check(
        &mut results,
        seen.iter().any(|flash| flash == "Saved"),
        "and flashes Saved (the flash recorder works)",
    );

    println!("2. an outside edit stops writing and shows the banner");
    thread::sleep(Duration::from_millis(100));
    outside_swap(&mut page, "Mine one", "Outside one")?;
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside one"),
        "the other program wrote the file",
    );
    wait_until(
        &mut page,
        "!document.querySelector('.ed-autosaved.show')",
        30_000,
    )?;
    page.evaluate("window.__flashes = []")?;
    edit(&mut page, "Mine two")?;
    check(
        &mut results,
        wait_banner(&mut page, true, 7000)?,
        "the banner appears on the next save",
    );
    let bar = banner(&mut page)?;
    let bar_text = bar["text"].as_str().unwrap_or("");
    let shown = if bar.is_null() {
        "undefined".to_string()
    } else {
        bar_text.to_string()
    };
    check(
        &mut results,
        !bar.is_null()
            && bar_text.contains("deck.bento.html was changed by another program")
            && bar["load"] == true
            && bar["keep"] == true,
        format!("it names the file and offers both choices ({shown})"),
    );
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside one"),
        "the other program’s edit is still on disk",
    );
    edit(&mut page, "Mine three")?;
    thread::sleep(Duration::from_millis(3600));
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside one"),
        "a later auto-save writes nothing",
    );
    let fl: Vec<String> = flashes(&mut page)?
        .into_iter()
        .filter(|flash| !flash.is_empty())
        .collect();
    check(
        &mut results,
        fl.is_empty(),
        format!(
            "no \"Saved\" or \"Backed up in this browser\" flash beside the banner ({})",
            serde_json::to_string(&fl).map_err(invalid)?
        ),
    );
    check(
        &mut results,
        dirty(&mut page)?,
        "the deck shows unsaved changes",
    );

    println!("3. ⌘S with the banner up");
    press_control_s(&mut page)?;
    thread::sleep(Duration::from_millis(500));
    let st = toast_text(&mut page)?;
    check(
        &mut results,
        st.starts_with("Not saved — deck.bento.html was changed by another program"),
        format!(
            "⌘S says why it did not save ({})",
            serde_json::to_string(&st).map_err(invalid)?
        ),
    );
    check(
        &mut results,
        !banner(&mut page)?.is_null(),
        "the banner is still up",
    );
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside one"),
        "and nothing was written",
    );

    println!("4. Load the version on disk");
    let before = disk(&mut page)?;
    press(&mut page, ".ed-disk-load", &mut results)?;
    check(
        &mut results,
        wait_banner(&mut page, false, 7000)?,
        "the banner goes",
    );
    check(
        &mut results,
        title(&mut page)? == json!("Outside one"),
        "the deck is the version on disk",
    );
    let lt = toast_text(&mut page)?;
    check(
        &mut results,
        lt == "Loaded the version on disk — your edits are in Version history",
        format!(
            "the toast says where the edits went ({})",
            serde_json::to_string(&lt).map_err(invalid)?
        ),
    );
    check(
        &mut results,
        !dirty(&mut page)?,
        "the deck is not dirty",
    );
    thread::sleep(Duration::from_millis(3600));
    let after = disk(&mut page)?;
    check(
        &mut results,
        after["at"] == before["at"] && after["text"] == before["text"],
        "the file is not rewritten after loading it",
    );
    page.evaluate("window.bento.undo()")?;
    check(
        &mut results,
        title(&mut page)? == json!("Mine three"),
        "⌘Z brings the edits back",
    );
    check(
        &mut results,
        wait_disk_title(&mut page, "Mine three", 7000)?,
        "writing resumed: the undone-to edits reach the file",
    );

    println!("5. Keep mine");
    thread::sleep(Duration::from_millis(100));
    outside_swap(&mut page, "Mine three", "Outside two")?;
    edit(&mut page, "Mine four")?;
    check(
        &mut results,
        wait_banner(&mut page, true, 7000)?,
        "a second outside edit brings the banner back",
    );
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside two"),
        "not overwritten",
    );
    press(&mut page, ".ed-disk-keep", &mut results)?;
    check(
        &mut results,
        wait_disk_title(&mut page, "Mine four", 4000)?,
        "Keep mine writes this deck over the file",
    );
    check(
        &mut results,
        banner(&mut page)?.is_null(),
        "the banner goes",
    );
    let kept_toast = toast_text(&mut page)?;
    check(
        &mut results,
        kept_toast == "Saved",
        format!(
            "and says Saved ({})",
            serde_json::to_string(&kept_toast).map_err(invalid)?
        ),
    );
    thread::sleep(Duration::from_millis(100));
    outside_swap(&mut page, "Mine four", "Outside three")?;
    edit(&mut page, "Mine five")?;
    check(
        &mut results,
        wait_banner(&mut page, true, 7000)?,
        "tracking resumed: the next outside edit is caught",
    );
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("Outside three"),
        "and is not overwritten — Keep mine wrote once",
    );

    println!("6. a version on disk with a password");
    page.evaluate(ENCRYPT)?;
    check(
        &mut results,
        disk(&mut page)?["title"] == json!("bento/enc"),
        "the file on disk is now password-protected",
    );
    press(&mut page, ".ed-disk-load", &mut results)?;
    let asked = wait_until(
        &mut page,
        "!!document.querySelector('dialog.ed-disk-pw[open]')",
        3000,
    )?;
    check(&mut results, asked, "Load asks for the file’s password");
    if asked {
        fill_selector(&mut page, "dialog.ed-disk-pw input", "wrong horse")?;
        click_selector(&mut page, "dialog.ed-disk-pw .ok")?;
        let error_text_expr =
            "document.querySelector('dialog.ed-disk-pw .ed-pwerr')?.textContent ?? ''";
        wait_until(&mut page, &format!("!!({error_text_expr})"), 5000)?;
        let error_text = page.evaluate(&format!("({error_text_expr})"))?;
        check(
            &mut results,
            error_text
                .as_str()
                .is_some_and(|text| text.contains("Wrong password")),
            "a wrong password is refused",
        );
        check(
            &mut results,
            title(&mut page)? == json!("Mine five"),
            "and loads nothing",
        );
        fill_selector(&mut page, "dialog.ed-disk-pw input", "right horse")?;
        click_selector(&mut page, "dialog.ed-disk-pw .ok")?;
        check(
            &mut results,
            wait_banner(&mut page, false, 7000)?,
            "the right one loads it",
        );
        check(
            &mut results,
            title(&mut page)? == json!("Locked outside"),
            "the deck is the decrypted version on disk",
        );
        edit(&mut page, "Mine six")?;
        let end = Instant::now() + Duration::from_secs(7);
        let mut saved: Option<String> = None;
        while Instant::now() < end {
            let d = disk(&mut page)?;
            if !d["at"].is_null() && d["title"] == json!("bento/enc") {
                let value = decrypted_title(&mut page)?;
                saved = value.as_str().map(String::from);
                if saved.as_deref() == Some("Mine six") {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
        check(
            &mut results,
            saved.as_deref() == Some("Mine six"),
            format!(
                "the next save is encrypted with that password ({})",
                saved.as_deref().unwrap_or("null")
            ),
        );
    }

    let events = page.take_events();
    let dialogs: Vec<String> = events
        .iter()
        .filter(|event| event["method"] == "Page.javascriptDialogOpening")
        .filter_map(|event| event["params"]["message"].as_str().map(String::from))
        .collect();
    let errors: Vec<String> = events
        .iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect();
    check(
        &mut results,
        dialogs.is_empty(),
        format!("no alert or confirm along the way ({})", dialogs.join(" | ")),
    );
    check(
        &mut results,
        errors.is_empty(),
        format!("no page errors ({})", errors.join(" | ")),
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    let failed = total - passed;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "command": "test-slides-disk-change-browser",
                "shell_sha256": shell_hash,
                "original_source_sha256": PIN,
                "checks": total,
                "passed": passed,
                "failed": failed
            }))
            .map_err(invalid)?
        );
    }
    println!("\n{passed}/{total} checks passed");
    if failed > 0 {
        return Err(invalid(format!(
            "{failed} slides disk-change browser checks failed"
        )));
    }
    println!("slides disk-change: outside edit banner, load, keep mine and password-protected disk load");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_disk_change_pins_the_complete_original() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(handles("test-slides-disk-change-browser"));
        assert!(!handles("test-disk-change-browser"));
        assert_eq!(normalized_hash(&root.join(SOURCE)).unwrap(), PIN);
        assert!(LAUNCH_QUEUE.contains("launchQueue"));
        assert!(HELPERS.contains("window.__flashes"));
    }
}
