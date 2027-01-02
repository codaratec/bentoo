// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged spaces sealed-space browser rig.
//! The original wrapper is pinned; an identity-sealed space keeps its content
//! out of IndexedDB and its save, shows the neutral title, asks no recovery copy
//! of a refusing host and purges an earlier unsealed snapshot, with an unsealed
//! control on every row; a password space gates, unlocks and stays neutral.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Request, Scratch, Session};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const SOURCE: &str = "scripts/test-spaces-sealed-browser.mjs";
const PIN: &str = "029de5d95eeaf09589cb45a87d66c90ce96712ba8fb1259c78120eb4a91679c1";
/// The original's `bento/spaces` literal predates the renaming to `bentoo/`;
/// `appConfig().appName` now brands every neutral title `bentoo/spaces`.
const NEUTRAL: &str = "bentoo/spaces";
const DB: &str = "bento-spaces-autosave";
const NOTICE: &str = "Crash recovery is off for this space";
const PASS: &str = "correct horse battery staple";
const FSA_MOCK: &str = r#"(()=>{
  window.__written = []
  const handle = { name: 'sealed.bento.html', async createWritable() {
    return { async write(blob) { window.__written.push(await blob.text()) }, async close() {} }
  } }
  window.showSaveFilePicker = async () => handle
})();"#;
const REFUSING_HOST: &str = r#"(()=>{
  window.__bentoHost = { ops: ['store'] }
  window.__sets = 0
  window.__notices = []
  const CH = '__bento_tray__'
  window.addEventListener('message', (ev) => {
    const d = ev.data
    if (!d || d[CH] !== true || d.dir !== 'req') return
    let result = { ok: true }
    if (d.op === 'store.set' && d.payload?.name === 'recovery') { window.__sets++; result = { ok: false, reason: 'too-large' } }
    if (d.op === 'store.get') result = { ok: true, bytes: null }
    if (d.op === 'store.list') result = { ok: true, names: [] }
    window.postMessage({ [CH]: true, dir: 'res', id: d.id, result }, '*')
  })
  new MutationObserver((ms) => {
    for (const m of ms) {
      const s = m.target.nodeType === 1 ? m.target.closest?.('.sp-status') : m.target.parentElement?.closest('.sp-status')
      if (s && m.type === 'childList' && s.textContent) window.__notices.push(s.textContent)
    }
  }).observe(document, { subtree: true, childList: true })
})();"#;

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
            "spaces sealed original source changed; review its complete body before updating the pin",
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

fn joined(values: &[String]) -> String {
    values.join(", ")
}

fn visible_expression(selector: &str) -> String {
    format!(
        "(()=>{{const e=document.querySelector({});if(!e)return false;const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(e).display!=='none'&&getComputedStyle(e).visibility!=='hidden'}})()",
        json!(selector)
    )
}

fn title_of(page: &mut Page) -> io::Result<String> {
    Ok(page
        .evaluate("document.title")?
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn exceptions(page: &mut Page) -> Vec<String> {
    page.take_events()
        .into_iter()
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

fn open_ctx_page(browser: &Browser, url: &str) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1280,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Page.navigate", json!({"url":url}))?;
    Ok(page)
}

fn booted(page: &mut Page) -> io::Result<()> {
    if sealed_boot::wait_until(
        page,
        "!!window.bento?.doc && !!document.querySelector('.sp-doctitle')",
        30_000,
    )? {
        Ok(())
    } else {
        Err(invalid(
            "spaces boot did not reach a document with .sp-doctitle",
        ))
    }
}

fn rename(page: &mut Page, value: &str) -> io::Result<()> {
    sealed_boot::fill_sel(page, ".sp-doctitle", value)?;
    sealed_boot::press(page, "Tab")?;
    sealed_boot::sleep_ms(60);
    Ok(())
}

fn navigate(page: &mut Page) -> io::Result<bool> {
    let before = page
        .evaluate(
            "(()=>{const e=document.querySelector('.sp-treelink.sp-here');return e?e.textContent:''})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    sealed_boot::click_expr(
        page,
        "document.querySelector('.sp-treelink:not(.sp-here)')",
    )?;
    sealed_boot::sleep_ms(300);
    let after = page
        .evaluate(
            "(()=>{const e=document.querySelector('.sp-treelink.sp-here');return e?e.textContent:''})()",
        )?
        .as_str()
        .unwrap_or("")
        .to_string();
    Ok(after != before)
}

fn click_menu_item(page: &mut Page, label: &str) -> io::Result<()> {
    sealed_boot::click_expr(
        page,
        &format!(
            "[...document.querySelectorAll('.bkm-item')].find((e)=>(e.querySelector('.bkm-text')?.textContent.trim()==={label})||(e.getAttribute('aria-label')==={label}))",
            label = json!(label)
        ),
    )?;
    sealed_boot::sleep_ms(80);
    Ok(())
}

fn fill_password_nth(page: &mut Page, index: usize, value: &str) -> io::Result<()> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let ready = page.evaluate(&format!(
            "document.querySelectorAll('input[type=password]').length > {index}"
        ))? == true;
        if ready {
            break;
        }
        if std::time::Instant::now() >= until {
            return Err(invalid("missing password input"));
        }
        sealed_boot::sleep_ms(50);
    }
    page.evaluate(&format!(
        r#"(()=>{{const el=document.querySelectorAll('input[type=password]')[{index}];if(!el)throw new Error('missing password input');el.focus();Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,{val});el.dispatchEvent(new Event('input',{{bubbles:true}}));return true}})()"#,
        index = index,
        val = json!(value)
    ))?;
    Ok(())
}

fn reload_row(
    results: &mut Vec<(bool, String)>,
    session: &mut Session,
    what: &str,
) -> io::Result<()> {
    match session.reload() {
        Ok(()) => check(
            results,
            true,
            format!("{what}: the store refused nothing before this reload"),
        ),
        Err(error) => {
            check(
                results,
                false,
                format!("{what}: {}", error.lines().next().unwrap_or(&error)),
            );
            session.reload_plain()?;
        }
    }
    Ok(())
}

fn finish(results: &mut Vec<(bool, String)>, session: Session, what: &str) -> bool {
    match session.close() {
        Ok(()) => {
            check(results, true, format!("{what}: the store refused nothing"));
            true
        }
        Err(error) => {
            check(results, false, format!("{what}: {error}"));
            false
        }
    }
}

struct Walk {
    sealed_after_goto: bool,
    title_boot: String,
    title_rename: String,
    navigated: bool,
    title_nav: String,
    title_later: String,
    written: String,
    idb: Vec<String>,
    serialized: String,
    banner: usize,
    snapshot: Value,
    errors: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
fn walk(
    results: &mut Vec<(bool, String)>,
    shell: &Path,
    dir: &Path,
    marked_doc: &str,
    mark: &str,
    sealed: bool,
) -> io::Result<Walk> {
    let browser = Browser::launch()?;
    let mut o = sealed_boot::open_sealed(
        &browser,
        "spaces",
        shell,
        dir,
        if sealed { "sealed" } else { "unsealed" },
        if sealed {
            Request::sealed().doc(marked_doc)
        } else {
            Request::unsealed().doc(marked_doc)
        },
    )?;
    o.add_init_script(FSA_MOCK)?;
    reload_row(
        results,
        &mut o,
        if sealed {
            "sealed walk, first reload"
        } else {
            "unsealed walk, first reload"
        },
    )?;
    booted(&mut o.page)?;
    let sealed_after_goto = o
        .page
        .evaluate("!!globalThis.__bentoTestSealProbe?.sealed()")?
        == true;
    let title_boot = title_of(&mut o.page)?;
    rename(&mut o.page, &format!("{mark} renamed"))?;
    let title_rename = title_of(&mut o.page)?;
    let navigated = navigate(&mut o.page)?;
    let title_nav = title_of(&mut o.page)?;
    sealed_boot::press(&mut o.page, "Control+s")?;
    let _ = sealed_boot::wait_until(&mut o.page, "window.__written.length > 0", 10_000)?;
    rename(&mut o.page, &format!("{mark} after save"))?;
    sealed_boot::sleep_ms(4000);
    let title_later = title_of(&mut o.page)?;
    let written = o
        .page
        .evaluate("window.__written.slice(-1)[0] ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let idb = sealed_boot::scan_indexed_db(&mut o.page, mark)?;
    let saved = if sealed {
        Some(sealed_boot::saved_file(&mut o.page)?)
    } else {
        None
    };
    let serialized = if let Some(saved) = &saved {
        saved.file.clone()
    } else {
        o.page
            .evaluate("window.bento.serializeAuto()")?
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    reload_row(
        results,
        &mut o,
        if sealed {
            "sealed walk, reload after the edits"
        } else {
            "unsealed walk, reload after the edits"
        },
    )?;
    let _ = sealed_boot::wait_until(&mut o.page, &visible_expression(".sp-banner"), 5000)?;
    let banner = sealed_boot::count_at(&mut o.page, ".sp-banner")?;
    let snapshot = o.page.evaluate(&format!(
        r#"new Promise((res) => {{
        const name = {db}, id = {id};
        const o = indexedDB.open(name)
        o.onsuccess = () => {{
            const db = o.result
            if (!db.objectStoreNames.contains('recovery')) {{ db.close(); res(null); return }}
            const g = db.transaction('recovery', 'readonly').objectStore('recovery').get(id)
            g.onsuccess = () => {{ db.close(); res(g.result ?? null) }}
            g.onerror = () => {{ db.close(); res(null) }}
        }}
        o.onerror = () => res(null)
    }})"#,
        db = json!(DB),
        id = json!("rig-sealed-space")
    ))?;
    o.collect_errors();
    let errors = o.errors.clone();
    finish(
        results,
        o,
        if sealed {
            "sealed walk"
        } else {
            "unsealed walk"
        },
    );
    drop(browser);
    Ok(Walk {
        sealed_after_goto,
        title_boot,
        title_rename,
        navigated,
        title_nav,
        title_later,
        written,
        idb,
        serialized,
        banner,
        snapshot,
        errors,
    })
}

fn first_title(html: &str) -> Option<String> {
    let re = Regex::new(r"<title>([^<]*)</title>").ok()?;
    re.captures(html)
        .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
}

pub fn handles(command: &str) -> bool {
    command == "test-spaces-sealed-browser"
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
    let mark = format!(
        "ZZSPACESEAL{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_millis()
    );
    let scratch = Scratch::new("spaces-sealed")?;
    let shell = sealed_boot::build_sealed_shell(root, "spaces", &scratch.join("shell"))?;
    let dir = scratch.join("docs");
    fs::create_dir_all(&dir)?;
    let mut results: Vec<(bool, String)> = vec![];

    // ---- the marked space: a fixed docId, the marker in its title and text ----
    let marked_doc: String;
    {
        let browser = Browser::launch()?;
        let mut session = sealed_boot::open_sealed(
            &browser,
            "spaces",
            &shell,
            &dir,
            "starter",
            Request::unsealed(),
        )?;
        let doc = session.page.evaluate(&format!(
            "(()=>{{const m={mark};const d=structuredClone(window.bento.doc);d.docId='rig-sealed-space';d.title=m;delete d.collab;const b=d.pages[0].blocks.find((x)=>typeof x.html==='string');b.html=m+' body text';return d}})()",
            mark = json!(mark)
        ))?;
        let page_count = doc["pages"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0);
        check(
            &mut results,
            page_count >= 2,
            format!("the space has pages to navigate between ({page_count})"),
        );
        marked_doc = serde_json::to_string(&doc).map_err(invalid)?;
        sealed_boot::close_page(&mut session.page);
        drop(browser);
    }
    let marked_url = sealed_boot::shell_with_doc(&shell, &marked_doc, &dir, "marked")?;

    println!("\nidentity-sealed space");
    let s = walk(&mut results, &shell, &dir, &marked_doc, &mark, true)?;
    check(
        &mut results,
        s.sealed_after_goto,
        "the marked space booted sealed (the probe says sealed after the navigation)",
    );
    check(
        &mut results,
        s.idb.is_empty(),
        format!(
            "NO IndexedDB store holds the marker ({})",
            if s.idb.is_empty() {
                "none".to_string()
            } else {
                joined(&s.idb)
            }
        ),
    );
    check(
        &mut results,
        !s.idb.contains(&format!("{DB}/recovery")),
        "no recovery snapshot (the autosave guard)",
    );
    check(
        &mut results,
        !s.idb.contains(&format!("{DB}/versions")),
        "no version (the save-path and throttled guards)",
    );
    check(
        &mut results,
        !s.written.is_empty(),
        format!(
            "⌘S wrote the file ({} bytes)",
            s.written.encode_utf16().count()
        ),
    );
    check(
        &mut results,
        s.written.contains(r#""kdf":"hkdf-kdoc""#),
        "the written body is an identity-sealed envelope",
    );
    check(
        &mut results,
        !s.written.contains("data-bento-preview"),
        "the written file carries no first-page preview",
    );
    check(
        &mut results,
        !s.written.contains(&mark),
        "the marker appears nowhere in the written file outside the envelope",
    );
    check(
        &mut results,
        !s.serialized.contains("data-bento-preview") && !s.serialized.contains(&mark),
        "the kernel probe's serialized save agrees: no preview, no marker",
    );
    let file_title = first_title(&s.written);
    check(
        &mut results,
        file_title.as_deref() == Some(NEUTRAL),
        format!(
            "the saved file's <title> is \"{NEUTRAL}\" ({})",
            file_title.as_deref().unwrap_or("undefined")
        ),
    );
    check(
        &mut results,
        s.title_boot == NEUTRAL,
        format!("tab title at boot is neutral ({})", s.title_boot),
    );
    check(
        &mut results,
        s.title_rename == NEUTRAL,
        format!(
            "tab title after a rename is neutral ({})",
            s.title_rename
        ),
    );
    check(&mut results, s.navigated, "page navigation happened");
    check(
        &mut results,
        s.title_nav == NEUTRAL,
        format!(
            "tab title after page navigation is neutral ({})",
            s.title_nav
        ),
    );
    check(
        &mut results,
        s.title_later == NEUTRAL,
        format!(
            "tab title after the save and later edits is neutral ({})",
            s.title_later
        ),
    );
    check(
        &mut results,
        s.snapshot.is_null(),
        "after reload: no recovery snapshot stored for this docId",
    );
    check(
        &mut results,
        s.banner == 0,
        "after reload: no recovery banner",
    );
    check(
        &mut results,
        s.errors.is_empty(),
        format!(
            "no page errors{}",
            if s.errors.is_empty() {
                String::new()
            } else {
                format!(": {}", s.errors[0])
            }
        ),
    );

    println!("\nunsealed control (same shell, same steps, no key handed over)");
    let c = walk(&mut results, &shell, &dir, &marked_doc, &mark, false)?;
    check(&mut results, !c.sealed_after_goto, "not sealed");
    check(
        &mut results,
        c.idb.contains(&format!("{DB}/recovery")),
        format!(
            "control: the recovery store DOES hold the marker ({})",
            if c.idb.is_empty() {
                "none".to_string()
            } else {
                joined(&c.idb)
            }
        ),
    );
    check(
        &mut results,
        c.idb.contains(&format!("{DB}/versions")),
        "control: the versions store DOES hold the marker",
    );
    check(
        &mut results,
        c.written.contains("data-bento-preview") && c.written.contains(&mark),
        "control: the written file DOES carry a preview and the marker",
    );
    check(
        &mut results,
        c.title_boot == format!("{mark} — {NEUTRAL}"),
        format!(
            "control: tab title at boot shows the document title ({})",
            c.title_boot
        ),
    );
    check(
        &mut results,
        c.title_rename == format!("{mark} renamed — {NEUTRAL}"),
        format!(
            "control: tab title after a rename shows it ({})",
            c.title_rename
        ),
    );
    check(
        &mut results,
        c.title_nav.starts_with(&mark),
        format!(
            "control: and after page navigation ({})",
            c.title_nav
        ),
    );
    check(
        &mut results,
        !c.snapshot.is_null()
            && serde_json::to_string(&c.snapshot)
                .unwrap_or_default()
                .contains(&mark),
        "control: after reload, a recovery snapshot IS stored for this docId",
    );
    check(
        &mut results,
        c.banner > 0,
        "control: after reload, the recovery banner IS shown",
    );
    check(
        &mut results,
        c.serialized.contains("data-bento-preview") && c.serialized.contains(&mark),
        "control: a serialized save DOES carry a preview and the marker",
    );
    let c_file_title = first_title(&c.written).unwrap_or_default();
    check(
        &mut results,
        c_file_title.contains(&mark),
        format!(
            "control: the saved file's <title> DOES carry the document title ({c_file_title})"
        ),
    );
    check(
        &mut results,
        c.title_later.starts_with(&mark),
        format!(
            "control: and after the save and later edits ({})",
            c.title_later
        ),
    );

    println!("\nsealed: the identity-sealed file reopened, at its gate");
    {
        let path = dir.join("identity-sealed.bento.html");
        fs::write(&path, &s.written)?;
        let url = sealed_boot::file_url(&path)?;
        let browser = Browser::launch()?;
        let mut page = open_ctx_page(&browser, &url)?;
        let _ = sealed_boot::wait_until(&mut page, &visible_expression(".sp-gate"), 30_000)?;
        check(
            &mut results,
            sealed_boot::count_at(&mut page, ".sp-gate")? > 0,
            "it opens at a gate (this build holds no key for it)",
        );
        let tt = title_of(&mut page)?;
        check(
            &mut results,
            tt == NEUTRAL,
            format!("tab title at the gate is neutral ({tt})"),
        );
        sealed_boot::close_page(&mut page);
        drop(browser);
    }
    {
        let path = dir.join("unsealed.bento.html");
        fs::write(&path, &c.written)?;
        let url = sealed_boot::file_url(&path)?;
        let browser = Browser::launch()?;
        let mut page = open_ctx_page(&browser, &url)?;
        booted(&mut page)?;
        check(
            &mut results,
            sealed_boot::count_at(&mut page, ".sp-gate")? == 0,
            "control: the unsealed file reopened opens with no gate",
        );
        let tt = title_of(&mut page)?;
        check(
            &mut results,
            tt.starts_with(&mark),
            format!("control: and its tab title DOES show the document title ({tt})"),
        );
        sealed_boot::close_page(&mut page);
        drop(browser);
    }

    println!("\npassword space: gate, unlock, rename, navigate");
    {
        let browser = Browser::launch()?;
        let mut page = open_ctx_page(&browser, &marked_url)?;
        booted(&mut page)?;
        let t_before = title_of(&mut page)?;
        check(
            &mut results,
            t_before.starts_with(&mark),
            format!(
                "control: before the password is set, the tab title DOES show the document title ({t_before})"
            ),
        );
        sealed_boot::click_sel(&mut page, ".sp-savemenu")?;
        click_menu_item(&mut page, "Encrypt with password…")?;
        fill_password_nth(&mut page, 0, PASS)?;
        fill_password_nth(&mut page, 1, PASS)?;
        page.evaluate(
            "(()=>{const e=document.querySelectorAll('input[type=password]')[1];if(!e)throw new Error('missing confirm input');e.focus();return true})()",
        )?;
        sealed_boot::press_enter(&mut page)?;
        let closed = sealed_boot::wait_until(
            &mut page,
            "document.querySelectorAll('input[type=password]').length === 0",
            30_000,
        )?;
        if !closed {
            return Err(invalid("password dialog did not close"));
        }
        let t_set = title_of(&mut page)?;
        check(
            &mut results,
            t_set == NEUTRAL,
            format!("tab title turns neutral once the password is set ({t_set})"),
        );
        let html = page
            .evaluate("window.bento.serializeAuto()")?
            .as_str()
            .unwrap_or("")
            .to_string();
        sealed_boot::close_page(&mut page);
        let path = dir.join("password.bento.html");
        fs::write(&path, html)?;
        let url = sealed_boot::file_url(&path)?;

        let mut page = open_ctx_page(&browser, &url)?;
        let visible = sealed_boot::wait_until(
            &mut page,
            &visible_expression(".sp-gate input[type=password]"),
            30_000,
        )?;
        if !visible {
            return Err(invalid("password gate did not appear"));
        }
        let t_gate = title_of(&mut page)?;
        check(
            &mut results,
            t_gate == NEUTRAL,
            format!("tab title at the password gate is neutral ({t_gate})"),
        );
        sealed_boot::fill_sel(&mut page, ".sp-gate input[type=password]", PASS)?;
        sealed_boot::press_enter(&mut page)?;
        booted(&mut page)?;
        let t_unlock = title_of(&mut page)?;
        check(
            &mut results,
            t_unlock == NEUTRAL,
            format!("tab title after unlock is neutral ({t_unlock})"),
        );
        rename(&mut page, &format!("{mark} renamed"))?;
        let t_rename = title_of(&mut page)?;
        check(
            &mut results,
            t_rename == NEUTRAL,
            format!("tab title after a rename is neutral ({t_rename})"),
        );
        check(&mut results, navigate(&mut page)?, "page navigation happened");
        let t_nav = title_of(&mut page)?;
        check(
            &mut results,
            t_nav == NEUTRAL,
            format!("tab title after page navigation is neutral ({t_nav})"),
        );
        sealed_boot::sleep_ms(5000);
        let idb = sealed_boot::scan_indexed_db(&mut page, &mark)?;
        check(
            &mut results,
            idb.is_empty(),
            format!(
                "NO IndexedDB store holds the marker ({})",
                if idb.is_empty() {
                    "none".to_string()
                } else {
                    joined(&idb)
                }
            ),
        );
        let errors = exceptions(&mut page);
        check(
            &mut results,
            errors.is_empty(),
            format!(
                "no page errors{}",
                if errors.is_empty() {
                    String::new()
                } else {
                    format!(": {}", errors[0])
                }
            ),
        );
        sealed_boot::close_page(&mut page);
        drop(browser);
    }
    {
        let browser = Browser::launch()?;
        let mut page = open_ctx_page(&browser, &marked_url)?;
        booted(&mut page)?;
        check(
            &mut results,
            sealed_boot::count_at(&mut page, ".sp-gate")? == 0,
            "control: with no password there is no gate",
        );
        let t_open = title_of(&mut page)?;
        check(
            &mut results,
            t_open.starts_with(&mark),
            format!(
                "control: the tab title on open DOES show the document title ({t_open})"
            ),
        );
        rename(&mut page, &format!("{mark} renamed"))?;
        let t_rename = title_of(&mut page)?;
        check(
            &mut results,
            t_rename.starts_with(&mark),
            format!("control: after a rename it DOES ({t_rename})"),
        );
        navigate(&mut page)?;
        let t_nav = title_of(&mut page)?;
        check(
            &mut results,
            t_nav.starts_with(&mark),
            format!("control: after page navigation it DOES ({t_nav})"),
        );
        sealed_boot::sleep_ms(5000);
        let idb = sealed_boot::scan_indexed_db(&mut page, &mark)?;
        check(
            &mut results,
            !idb.is_empty(),
            format!(
                "control: IndexedDB DOES hold the marker ({})",
                joined(&idb)
            ),
        );
        sealed_boot::close_page(&mut page);
        drop(browser);
    }

    // The marked space under a host that refuses the recovery copy.
    struct Hosted {
        sealed_after: bool,
        sets: i64,
        notices: i64,
    }
    let hosted = |results: &mut Vec<(bool, String)>, sealed: bool| -> io::Result<Hosted> {
        let browser = Browser::launch()?;
        let mut o = sealed_boot::open_sealed(
            &browser,
            "spaces",
            &shell,
            &dir,
            if sealed { "hosted-sealed" } else { "hosted-unsealed" },
            if sealed {
                Request::sealed().doc(&marked_doc)
            } else {
                Request::unsealed().doc(&marked_doc)
            },
        )?;
        o.add_init_script(REFUSING_HOST)?;
        reload_row(
            results,
            &mut o,
            if sealed {
                "sealed, hosted, reload"
            } else {
                "unsealed, hosted, reload"
            },
        )?;
        booted(&mut o.page)?;
        let sealed_after = o
            .page
            .evaluate("!!globalThis.__bentoTestSealProbe?.sealed()")?
            == true;
        rename(&mut o.page, &format!("{mark} hosted"))?;
        sealed_boot::sleep_ms(3500);
        rename(&mut o.page, &format!("{mark} hosted again"))?;
        sealed_boot::sleep_ms(3500);
        let r = o.page.evaluate(&format!(
            "(()=>({{sets: window.__sets, notices: window.__notices.filter((x)=>x.startsWith({notice})).length}}))()",
            notice = json!(NOTICE)
        ))?;
        let sets = r["sets"].as_i64().unwrap_or(0);
        let notices = r["notices"].as_i64().unwrap_or(0);
        finish(
            results,
            o,
            if sealed {
                "sealed, hosted"
            } else {
                "unsealed, hosted"
            },
        );
        drop(browser);
        Ok(Hosted {
            sealed_after,
            sets,
            notices,
        })
    };

    println!("\nrecovery-off notice under a refusing host");
    {
        let h = hosted(&mut results, true)?;
        check(&mut results, h.sealed_after, "sealed");
        check(
            &mut results,
            h.sets == 0,
            format!("sealed: the host was never asked for a recovery copy ({})", h.sets),
        );
        check(
            &mut results,
            h.notices == 0,
            format!("sealed: no recovery-off notice ({})", h.notices),
        );
        let hc = hosted(&mut results, false)?;
        check(
            &mut results,
            hc.sets >= 1 && hc.notices == 1,
            format!(
                "control: unsealed, the host refused a copy and the notice showed once ({} asked, {} shown)",
                hc.sets, hc.notices
            ),
        );
    }

    println!("\nplaintext an unsealed session left behind, then a sealed boot on the same storage");
    {
        let mx = format!("{mark}X");
        let my = format!("{mark}Y");
        let doc_of = |id: &str, title: &str| -> String {
            let mut value: Value = serde_json::from_str(&marked_doc).unwrap_or(Value::Null);
            value["docId"] = json!(id);
            value["title"] = json!(title);
            value.to_string()
        };
        let leave = |browser: &Browser, doc: &str, edit: &str, tag: &str| -> io::Result<String> {
            let mut o = sealed_boot::open_sealed(
                browser,
                "spaces",
                &shell,
                &dir,
                tag,
                Request::unsealed().doc(doc),
            )?;
            booted(&mut o.page)?;
            rename(&mut o.page, edit)?;
            sealed_boot::sleep_ms(5000);
            sealed_boot::close_page(&mut o.page);
            Ok(o.url)
        };
        let banner_and_history = |page: &mut Page| -> io::Result<(usize, usize)> {
            let _ = sealed_boot::wait_until(page, &visible_expression(".sp-banner"), 4000)?;
            let banner = sealed_boot::count_at(page, ".sp-banner")?;
            sealed_boot::click_sel(page, ".sp-savemenu")?;
            click_menu_item(page, "Version history…")?;
            sealed_boot::sleep_ms(800);
            let versions = sealed_boot::count_at(page, ".sp-ab-version")?;
            Ok((banner, versions))
        };

        // control: an unsealed reboot of X on the same storage IS offered the copy
        {
            let ctx = Browser::launch()?;
            let x_url = leave(
                &ctx,
                &doc_of("rig-left-x", &mx),
                &format!("{mx} edited"),
                "left-x-ctl",
            )?;
            let mut again = sealed_boot::open_sealed(
                &ctx,
                "spaces",
                &shell,
                &dir,
                "again-x",
                Request::unsealed().url(&x_url),
            )?;
            booted(&mut again.page)?;
            let (banner, versions) = banner_and_history(&mut again.page)?;
            check(
                &mut results,
                banner > 0,
                format!(
                    "control: an UNSEALED reboot of X on the same storage IS offered the banner ({banner})"
                ),
            );
            check(
                &mut results,
                versions > 0,
                format!(
                    "control: and its version history DOES list X's versions ({versions})"
                ),
            );
            finish(&mut results, again, "unsealed reboot of X");
            drop(ctx);
        }

        let ctx = Browser::launch()?;
        let x_url = leave(
            &ctx,
            &doc_of("rig-left-x", &mx),
            &format!("{mx} edited"),
            "left-x",
        )?;
        leave(
            &ctx,
            &doc_of("rig-left-y", &my),
            &format!("{my} edited"),
            "left-y",
        )?;
        {
            let mut probe = open_ctx_page(&ctx, &x_url)?;
            booted(&mut probe)?;
            let before = sealed_boot::scan_indexed_db(&mut probe, &mx)?;
            check(
                &mut results,
                before.contains(&format!("{DB}/recovery"))
                    && before.contains(&format!("{DB}/versions")),
                format!(
                    "precondition: the unsealed session left X's snapshot and a version ({})",
                    joined(&before)
                ),
            );
            sealed_boot::close_page(&mut probe);
        }
        let mut sealed_x = sealed_boot::open_sealed(
            &ctx,
            "spaces",
            &shell,
            &dir,
            "sealed-x",
            Request::sealed().url(&x_url),
        )?;
        booted(&mut sealed_x.page)?;
        let (banner, versions) = banner_and_history(&mut sealed_x.page)?;
        check(
            &mut results,
            banner == 0,
            format!("a SEALED boot of X on the same storage offers NO banner ({banner})"),
        );
        check(
            &mut results,
            versions == 0,
            format!("and its version history shows NOTHING ({versions})"),
        );
        sealed_boot::sleep_ms(500);
        let left_x = sealed_boot::scan_indexed_db(&mut sealed_x.page, &mx)?;
        check(
            &mut results,
            left_x.is_empty(),
            format!(
                "afterwards NO IndexedDB store holds X's plaintext ({})",
                if left_x.is_empty() {
                    "none".to_string()
                } else {
                    joined(&left_x)
                }
            ),
        );
        let left_y = sealed_boot::scan_indexed_db(&mut sealed_x.page, &my)?;
        check(
            &mut results,
            left_y.contains(&format!("{DB}/recovery"))
                && left_y.contains(&format!("{DB}/versions")),
            format!(
                "a SECOND document's (Y) snapshot and version survive the sealed boot of X ({})",
                if left_y.is_empty() {
                    "none".to_string()
                } else {
                    joined(&left_y)
                }
            ),
        );
        finish(&mut results, sealed_x, "sealed boot of X");
        drop(ctx);
    }

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-spaces-sealed-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("spaces sealed checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn native_spaces_sealed_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-spaces-sealed-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-spaces-sealed-browser"));
        assert!(!handles("test-spaces-sealed-browser-extra"));
    }
}
