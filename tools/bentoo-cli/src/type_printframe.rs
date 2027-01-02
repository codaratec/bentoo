// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged type print-frame security rig. The
//! original wrapper is pinned; it proves the saved file's preview stays inert,
//! CSS-only payloads reach neither print nor the preview, a style id cannot
//! end its CSS string, the print builder emits inert markup that runs inert in
//! a same-origin frame, the print frame inherits the identity CSP, and the
//! real shell boots and prints under a hash-only policy.
use crate::browser::{Browser, Page};
use crate::sealed_boot::{self, Scratch};
use base64::Engine;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::{Path, PathBuf}, time::{Duration, Instant}};

const SOURCE: &str = "scripts/test-type-printframe-browser.mjs";
const PIN: &str = "35581bc2660e19526764d1c0e337d62c26256d3ff08162f2df0c0d2d294c47a3";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const NO_FSA: &str = "try{delete window.showSaveFilePicker}catch{}";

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
            "type printframe original source changed; review its complete body before updating the pin",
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

fn open_page(browser: &Browser, url: &str, inits: &[&str]) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.set_mock_routes(vec![])?;
    for source in inits {
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": source}),
        )?;
    }
    page.set_auto_dismiss_dialogs(true);
    page.command("Page.navigate", json!({"url": url}))?;
    Ok(page)
}

fn wait_doc(page: &mut Page, millis: u64) -> io::Result<()> {
    sealed_boot::wait_until(page, "!!window.bento?.doc", millis)?;
    Ok(())
}

fn request_urls_matching(page: &mut Page, needle: &str) -> Vec<String> {
    page.take_events()
        .iter()
        .filter(|event| event["method"] == "Network.requestWillBeSent")
        .filter_map(|event| {
            event["params"]["request"]["url"]
                .as_str()
                .map(str::to_string)
        })
        .filter(|url| url.contains(needle))
        .collect()
}

/// A stable `.bento.html` download in `dir`, read as lossy UTF-8.
fn wait_download(dir: &Path, secs: u64) -> io::Result<String> {
    let until = Instant::now() + Duration::from_secs(secs);
    let mut last_size = 0u64;
    loop {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".bento.html") || name.ends_with(".crdownload") {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    let size = meta.len();
                    if meta.is_file()
                        && size > 0
                        && size == last_size
                        && !dir.join(format!("{name}.crdownload")).exists()
                    {
                        return Ok(String::from_utf8_lossy(&fs::read(entry.path())?).into_owned());
                    }
                    last_size = size;
                }
            }
        }
        if Instant::now() >= until {
            return Err(invalid("no stable .bento.html download appeared"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn save_through_download(page: &mut Page, dir: &Path) -> io::Result<String> {
    fs::create_dir_all(dir)?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.evaluate("(()=>{window.bento.save();return true})()")?;
    wait_download(dir, 15)
}

/// `saved[at..end]` with `at` rewound to the '<' that opens the preview
/// element, exactly as the rig slices the preview fragment.
fn preview_fragment(saved: &str, rewind: bool) -> String {
    let at = saved.find("data-bento-preview");
    let Some(at) = at else { return String::new() };
    let Some(rel) = saved[at..].find("<script data-bento-preview") else {
        return String::new();
    };
    let end = at + rel;
    if end <= at {
        return String::new();
    }
    if rewind {
        let start = saved[..at].rfind('<').unwrap_or(at);
        saved[start..end].to_string()
    } else {
        saved[at..end].to_string()
    }
}

fn hash_script(script: &str) -> String {
    let digest = Sha256::digest(script.as_bytes());
    format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(digest))
}

/// The per-engine harness the rig writes as plain HTML files: print's own
/// mechanism (un-sandboxed iframe, document.write, parent post-processing)
/// with the two probe vectors appended.
fn harness_html(print_html: &str, csp: bool, own_meta: bool) -> io::Result<String> {
    let meta_re =
        Regex::new(r#"(?i)<meta http-equiv="Content-Security-Policy"[^>]*>"#)
            .map_err(|e| invalid(e.to_string()))?;
    let base = if own_meta {
        print_html.to_string()
    } else {
        meta_re.replace(print_html, "").into_owned()
    };
    let probe = base.replacen(
        "</body>",
        "<script>top.__probe.script = 1</script><img src=\"x:\" onerror=\"top.__probe.onerror = 1\"></body>",
        1,
    );
    let literal = serde_json::to_string(&probe).map_err(invalid)?;
    let literal = literal.replace("</", "<\\/");
    let script = format!(
        r#"window.__probe = {{ script: 0, onerror: 0 }};
var frame = document.createElement('iframe');
frame.style.cssText = 'position:fixed;right:0;bottom:0;width:1px;height:1px;opacity:0;border:0';
document.body.appendChild(frame);
var win = frame.contentWindow;
win.document.open(); win.document.write({literal}); win.document.close();
setTimeout(function () {{
  var dom = false;
  try {{
    var bodies = win.document.querySelectorAll('.t-body');
    if (bodies.length) {{ bodies[0].style.position = 'relative'; for (var i = 1; i < bodies.length; i++) bodies[i].innerHTML = bodies[0].innerHTML; }}
    dom = bodies.length > 0 && win.document.querySelector('.t-body').style.position === 'relative';
  }} catch (e) {{ dom = false }}
  var r = {{ csp: {csp_label}, ownMeta: {own_meta}, script: window.__probe.script, onerror: window.__probe.onerror, postProcessing: dom }};
  window.__result = r; document.title = JSON.stringify(r);
}}, 600);"#,
        literal = literal,
        csp_label = if csp { "'hash-only'" } else { "'none'" },
        own_meta = own_meta,
    );
    let policy = if csp {
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src {}; style-src 'unsafe-inline'; img-src data: blob: https:; font-src data: blob:; object-src 'none'; base-uri 'none'; form-action 'none'\">",
            hash_script(&script)
        )
    } else {
        String::new()
    };
    Ok(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">{policy}<title>pending</title></head><body><script>{script}</script></body></html>"
    ))
}

/// The executable inline scripts of the shell, as a host hashing them sees
/// them: every `<script>` whose type is absent, `text/javascript` or `module`.
fn executable_scripts(shell: &str) -> io::Result<Vec<String>> {
    let re = Regex::new(r#"<script(\s[^>]*)?>(?s)(.*?)</script>"#)
        .map_err(|e| invalid(e.to_string()))?;
    let type_re = Regex::new(r#"(?i)\btype\s*=\s*["']?([^"'\s>]+)"#)
        .map_err(|e| invalid(e.to_string()))?;
    let mut execs = vec![];
    for caps in re.captures_iter(shell) {
        let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let executable = match type_re.captures(attrs) {
            Some(t) => {
                let value = t.get(1).unwrap().as_str().to_lowercase();
                value == "text/javascript" || value == "module"
            }
            None => true,
        };
        if executable {
            execs.push(caps.get(2).unwrap().as_str().to_string());
        }
    }
    Ok(execs)
}

/// The sync-time payload setters, keyed as the rig names them. Each writes one
/// document value the way a synced op lands (no parseDoc).
fn set_field_js(field: &str, value_json: &str) -> String {
    let assignment = match field {
        "type.family" | "type.size" => {
            let key = field.rsplit('.').next().unwrap_or("family");
            format!("d.type=Object.assign(d.type||{{}},{{{}:{}}})", key, value_json)
        }
        "page.width" | "page.height" | "page.marginTop" | "page.marginX" | "page.marginBottom"
        | "page.marginLeft" | "page.marginRight" => {
            let key = field.rsplit('.').next().unwrap_or("width");
            format!("d.page=Object.assign(d.page||{{}},{{{}:{}}})", key, value_json)
        }
        "block.align" | "block.lh" | "block.sb" | "block.sa" | "block.ind" => {
            let key = field.rsplit('.').next().unwrap_or("align");
            format!("d.body[0].{}={}", key, value_json)
        }
        "style.align" | "style.lh" | "style.sb" => {
            let key = field.rsplit('.').next().unwrap_or("align");
            format!(
                "d.styles={{s1:Object.assign({{id:'s1',name:'S',kind:'para'}},{{{}:{}}})}};d.body[0].styleId='s1'",
                key, value_json
            )
        }
        "theme.background" => format!("d.theme=Object.assign(d.theme||{{}},{{background:{}}})", value_json),
        other => return format!("throw new Error('unknown payload field {other}')"),
    };
    format!("(()=>{{const d=window.bento.doc;{assignment};return true}})()")
}

/// The page/type breakout setters of section 0 and 1.
fn break_field_js(field: &str, break_json: &str) -> String {
    let assignment = match field {
        "type.family" | "type.size" => {
            let key = field.rsplit('.').next().unwrap_or("family");
            format!("d.type=Object.assign(d.type||{{}},{{{}:{}}})", key, break_json)
        }
        "page.width" | "page.height" | "page.marginTop" | "page.marginX" | "page.marginBottom"
        | "page.marginLeft" | "page.marginRight" => {
            let key = field.rsplit('.').next().unwrap_or("width");
            format!("d.page=Object.assign(d.page||{{}},{{{}:{}}})", key, break_json)
        }
        other => return format!("throw new Error('unknown breakout field {other}')"),
    };
    format!("(()=>{{const d=window.bento.doc;{assignment};return true}})()")
}

pub fn handles(command: &str) -> bool {
    command == "test-type-printframe-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    let mut emit: Option<PathBuf> = None;
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => machine = true,
            "--emit" => {
                let dir = iter
                    .next()
                    .ok_or_else(|| invalid("--emit needs a directory"))?;
                emit = Some(PathBuf::from(dir));
            }
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let scratch = Scratch::new("type-printframe")?;
    let out_dir = emit.clone().unwrap_or_else(|| scratch.join("harness"));
    fs::create_dir_all(&out_dir)?;
    let shell_path = root.join(SHELL);
    let shell_url = sealed_boot::file_url(&shell_path)?;
    let browser = Browser::launch()?;
    let mut results: Vec<(bool, String)> = vec![];
    let break_value = "x;}</style><script>top.__pwned=(top.__pwned||0)+1</script><style>";
    let break_json = json!(break_value).to_string();
    let qbreak = "0\" onmouseover=\"top.__pwned=1\" data-x=\"";
    let fields = [
        "type.family",
        "type.size",
        "page.width",
        "page.height",
        "page.marginTop",
        "page.marginX",
        "page.marginBottom",
        "page.marginLeft",
        "page.marginRight",
    ];

    // ───── 0. the PREVIEW written into every saved file (first: the worst case)
    println!("\n0. the preview in a saved file stays inert, whatever a synced value carries\n");
    let mut export_index = 0;
    for field in fields {
        let mut p = open_page(&browser, &shell_url, &[NO_FSA])?;
        wait_doc(&mut p, 15_000)?;
        p.evaluate(&break_field_js(field, &break_json))?;
        export_index += 1;
        let dir = scratch.join(&format!("dl-0-{export_index}"));
        let saved = save_through_download(&mut p, &dir)?;
        let frag = preview_fragment(&saved, true);
        let scan = p.evaluate(&format!(
            "((f)=>{{const t=document.createElement('template');t.innerHTML=f;return {{scripts:t.content.querySelectorAll('script').length,styles:t.content.querySelectorAll('style').length}}}})({frag})",
            frag = json!(frag)
        ))?;
        let file = scratch.join(&format!("saved-{field}.bento.html"));
        fs::write(&file, &saved)?;
        let mut o = open_page(&browser, &sealed_boot::file_url(&file)?, &[])?;
        wait_doc(&mut o, 15_000)?;
        let ran = o.evaluate("window.__pwned ?? 0")?.as_i64().unwrap_or(-1);
        let scripts = scan["scripts"].as_i64().unwrap_or(-1);
        let styles = scan["styles"].as_i64().unwrap_or(-1);
        check(
            &mut results,
            !frag.is_empty() && scripts == 0 && styles <= 1 && ran == 0,
            format!(
                "{field}: the saved file's preview holds no script ({scripts}) and no breakout ({styles} style), and opening it runs nothing ({ran}){}",
                if frag.is_empty() { " — NO PREVIEW FOUND" } else { "" }
            ),
        );
        sealed_boot::close_page(&mut o);
        sealed_boot::close_page(&mut p);
    }

    // ───── 0b. CSS-only payloads (NO `<`): only the use-site normalisation stops these
    println!("\n0b. CSS-only payloads (no `<`) from a synced op reach neither print nor the saved preview\n");
    let css_tag = "p";
    let css_payloads: Vec<(&str, String)> = vec![
        ("type.family", format!("serif;}}*{{background:url(http://rc.test/{css_tag}-family)}}")),
        ("type.size", format!("17px;}}*{{background:url(http://rc.test/{css_tag}-size)}}")),
        ("page.width", format!("100px;background:url(http://rc.test/{css_tag}-width)")),
        ("page.height", format!("100px;background:url(http://rc.test/{css_tag}-height)")),
        ("page.marginTop", format!("10px;background:url(http://rc.test/{css_tag}-mt)")),
        ("page.marginX", format!("10px;background:url(http://rc.test/{css_tag}-mx)")),
        ("page.marginBottom", format!("10px;background:url(http://rc.test/{css_tag}-mb)")),
        ("block.align", format!("left;background:url(http://rc.test/{css_tag}-align)")),
        ("block.lh", format!("1;background:url(http://rc.test/{css_tag}-lh)")),
        ("block.sb", format!("1;background:url(http://rc.test/{css_tag}-sb)")),
        ("block.sa", format!("1;background:url(http://rc.test/{css_tag}-sa)")),
        ("block.ind", format!("1;background:url(http://rc.test/{css_tag}-ind)")),
        ("style.align", format!("left;background:url(http://rc.test/{css_tag}-salign)")),
        ("style.lh", format!("1;background:url(http://rc.test/{css_tag}-slh)")),
        ("style.sb", format!("1;background:url(http://rc.test/{css_tag}-ssb)")),
        ("theme.background", format!("rgb(0,0,0);}}*{{background:url(http://rc.test/{css_tag}-theme)}}")),
    ];
    let mut export_index = 100;
    for (field, payload_text) in css_payloads {
        let mut hits: Vec<String> = vec![];
        let mut p = open_page(&browser, &shell_url, &[NO_FSA])?;
        wait_doc(&mut p, 15_000)?;
        let fixture = json!({
            "format": "bento/type", "docId": "doc-css", "title": "t",
            "footnotes": {"n1": "note"},
            "body": [{"id": "b1", "kind": "para", "text": "Hello", "notes": [{"id": "n1", "at": 1}]}],
        });
        p.evaluate(&format!(
            "window.bento.loadDoc({fixture})",
            fixture = json!(fixture.to_string())
        ))?;
        p.evaluate(&set_field_js(field, &json!(payload_text).to_string()))?;
        let printed = p
            .evaluate(
                "(async()=>{const src=window.bento.printHtml();const f=document.createElement('iframe');document.body.appendChild(f);f.contentWindow.document.open();f.contentWindow.document.write(src);f.contentWindow.document.close();await new Promise((r)=>setTimeout(r,600));f.remove();return src})()",
            )?
            .as_str()
            .unwrap_or("")
            .to_string();
        export_index += 1;
        let dir = scratch.join(&format!("dl-0b-{export_index}"));
        let saved = save_through_download(&mut p, &dir)?;
        hits.extend(request_urls_matching(&mut p, "rc.test"));
        let preview = preview_fragment(&saved, false);
        let file = scratch.join(&format!("css-{field}.bento.html"));
        fs::write(&file, &saved)?;
        let mut o = open_page(&browser, &sealed_boot::file_url(&file)?, &[])?;
        wait_doc(&mut o, 15_000)?;
        sealed_boot::sleep_ms(400);
        hits.extend(request_urls_matching(&mut o, "rc.test"));
        let printed_hit = printed.contains("rc.test");
        let preview_hit = preview.contains("rc.test");
        check(
            &mut results,
            !preview.is_empty() && !printed_hit && !preview_hit && hits.is_empty(),
            format!(
                "{field}: a CSS-only payload is in neither the print output ({printed_hit}) nor the saved preview ({preview_hit}), and nothing was requested ({}){}",
                hits.len(),
                if preview.is_empty() { " — NO PREVIEW FOUND" } else { "" }
            ),
        );
        sealed_boot::close_page(&mut o);
        sealed_boot::close_page(&mut p);
    }

    // ───────────────────────── 0c. a style id cannot end its CSS string
    println!("\n0c. a style id with a newline, CR or form feed stays inside its selector\n");
    let chars: &[(&str, char)] = &[("\\n", '\n'), ("\\r", '\r'), ("\\f", '\u{c}')];
    for (label, ch) in chars {
        for via in ["control", "file", "synced"] {
            let mut hits: Vec<String> = vec![];
            let mut p = open_page(&browser, &shell_url, &[])?;
            wait_doc(&mut p, 15_000)?;
            let tag = format!("{via}-{}", &label[1..]);
            let id = format!(
                "x{ch}]{{}}*{{background:url(http://rc.test/sid-{tag})}}"
            );
            let body = json!([{ "id": "b1", "kind": "para", "text": "Hello", "styleId": id }]);
            match via {
                "control" => {
                    p.evaluate(&format!(
                        r#"(()=>{{const id={id};const old=id.replace(/\\/g,'\\\\').replace(/"/g,'\\"');const st=document.createElement('style');st.textContent='.t-paper [data-style-id="'+old+'"]{{font-size:14px}}';document.head.appendChild(st);return true}})()"#,
                        id = json!(id)
                    ))?;
                }
                "file" => {
                    let mut styles = serde_json::Map::new();
                    styles.insert(
                        id.clone(),
                        json!({"id": id, "name": "S", "kind": "para", "size": 14}),
                    );
                    let mut fixture = json!({
                        "format": "bento/type", "docId": "doc-sid", "title": "t",
                        "body": body,
                    });
                    fixture["styles"] = Value::Object(styles);
                    p.evaluate(&format!(
                        "window.bento.loadDoc({fixture})",
                        fixture = json!(fixture.to_string())
                    ))?;
                }
                _ => {
                    let fixture = json!({
                        "format": "bento/type", "docId": "doc-sid", "title": "t",
                        "body": [{ "id": "b1", "kind": "para", "text": "Hello" }],
                    });
                    p.evaluate(&format!(
                        "window.bento.loadDoc({fixture})",
                        fixture = json!(fixture.to_string())
                    ))?;
                    p.evaluate(&format!(
                        "(()=>{{const id={id};const d=window.bento.store.doc;d.styles={{[id]:{{id,name:'S',kind:'para',size:14}}}};d.body[0].styleId=id;window.bento.editor.render();return true}})()",
                        id = json!(id)
                    ))?;
                }
            }
            sealed_boot::sleep_ms(400);
            let star = p
                .evaluate(
                    "[...document.styleSheets].flatMap((sh)=>{try{return [...sh.cssRules]}catch{return []}}).filter((r)=>r.selectorText==='*'&&/rc\\.test/.test(r.cssText)).length",
                )?
                .as_i64()
                .unwrap_or(-1);
            let rules = p
                .evaluate("document.getElementById('t-style-rules')?.textContent || ''")?
                .as_str()
                .unwrap_or("")
                .to_string();
            let size = p
                .evaluate(
                    "(()=>{const el=document.querySelector('#paper [data-block-id=\"b1\"], #paper [data-id=\"b1\"]')||document.querySelector('#paper [data-style-id]');return el?getComputedStyle(el).fontSize:''})()",
                )?
                .as_str()
                .unwrap_or("")
                .to_string();
            let kept = p
                .evaluate(&format!(
                    "Object.hasOwn(window.bento.doc.styles||{{}}, {id})",
                    id = json!(id)
                ))?
                .as_bool()
                .unwrap_or(false);
            hits.extend(request_urls_matching(&mut p, "rc.test"));
            match via {
                "control" => check(
                    &mut results,
                    !hits.is_empty() && star > 0,
                    format!(
                        "control {label}: the id escaped the OLD way breaks out (a * rule {star}, fetched {}), so the oracle can see it",
                        hits.len()
                    ),
                ),
                "file" => {
                    check(
                        &mut results,
                        hits.is_empty() && star == 0,
                        format!(
                            "file {label}: the id stays in its selector (no * rule {star}, fetched {})",
                            hits.len()
                        ),
                    );
                    check(
                        &mut results,
                        !kept,
                        format!("file {label}: and parseDoc refuses the id outright (kept {kept})"),
                    );
                }
                _ => {
                    check(
                        &mut results,
                        hits.is_empty() && star == 0,
                        format!(
                            "synced {label}: the id stays in its selector (no * rule {star}, fetched {}, rule written {})",
                            hits.len(),
                            rules.contains("data-style-id")
                        ),
                    );
                    check(
                        &mut results,
                        rules.contains("data-style-id") && size == "14px",
                        format!(
                            "synced {label}: and the style still APPLIES — the escaped selector matches its paragraph (font-size {size})"
                        ),
                    );
                }
            }
            sealed_boot::close_page(&mut p);
        }
    }

    // ─────────────────────────────────────────── 1. the builder emits inert markup
    println!("\n1. the print builder emits inert markup\n");
    let mut p1 = open_page(&browser, &shell_url, &[])?;
    wait_doc(&mut p1, 15_000)?;
    let h_value = r#""'><img src=x onerror="top.__pwned=(top.__pwned||0)+1"><script>top.__pwned=(top.__pwned||0)+1</script></style><style></style><script>top.__pwned=(top.__pwned||0)+1</script><svg onload="top.__pwned=(top.__pwned||0)+1"></svg><iframe srcdoc="x"></iframe><base href="javascript:1"><meta http-equiv="refresh" content="0;url=javascript:1">"#;
    let js = "javascript:top.__pwned=(top.__pwned||0)+1";
    let hostile = json!({
        "format": "bento/type", "docId": "doc-hostile", "title": h_value, "subtitle": h_value,
        "meta": { "author": h_value, "company": h_value, "subject": h_value },
        "type": { "family": "x;}</style><script>top.__pwned=(top.__pwned||0)+1</script><style>" },
        "styles": { "s1": { "id": "s1", "name": h_value, "kind": "para", "family": h_value, "color": "red;}</style><script>top.__pwned=1</script>" } },
        "fonts": [{ "family": h_value, "asset": "a1" }],
        "footnotes": { "n1": h_value },
        "body": [
            { "id": "b1", "kind": "h1", "text": format!("H1 {h_value}") },
            { "id": "b2", "kind": "para", "text": format!("Para {h_value}"), "styleId": "s1",
              "marks": [
                {"t":"link","from":0,"to":4,"href":js},
                {"t":"link","from":5,"to":9,"href":h_value},
                {"t":"font","from":0,"to":4,"family":h_value}],
              "notes": [{"id":"n1","at":4}], "fields": [{"at":0,"name":h_value}] },
            { "id": "b3", "kind": "quote", "text": format!("Quote {h_value}") },
            { "id": "b4", "kind": "ul", "text": format!("Item {h_value}") },
            { "id": "b5", "kind": "ol", "text": format!("Step {h_value}") },
            { "id": "b6", "kind": "cell", "text": format!("Head {h_value}"), "cell": {"table":"t1","cols":1,"head":true} },
            { "id": "b7", "kind": "cell", "text": format!("Cell {h_value}"), "cell": {"table":"t1","cols":1} },
            { "id": "b8", "kind": "caption", "text": format!("Caption {h_value}") },
            { "id": "b9", "kind": "image", "text": "", "image": {"src": js, "alt": h_value} },
            { "id": "b10", "kind": "image", "text": "", "image": {"src": "x\" onerror=\"top.__pwned=1", "alt": "a"} },
            { "id": "b11", "kind": "image", "text": "", "image": {"src": "data:text/html,<script>top.__pwned=1</script>", "alt": "a"} },
            { "id": "b12", "kind": "math", "text": format!("\\text{{{h_value}}}") },
            { "id": "b13", "kind": "embed", "text": "", "embed": {"app": "bento/dash", "view": "<svg onload=\"top.__pwned=1\"><script>top.__pwned=1</script><foreignObject><img src=x onerror=\"top.__pwned=1\"></foreignObject></svg>", "doc": {}} },
            { "id": "b14", "kind": "para", "text": format!("Tail {h_value}") },
        ],
    });
    let loaded = p1
        .evaluate(&format!(
            "(()=>{{try{{const r=window.bento.loadDoc({hostile});return typeof r==='object'&&r?JSON.stringify({{dropped:(r.dropped||[]).slice(0,4),note:r.findings?String(r.findings.length):null}}):String(r)}}catch(e){{return 'threw:'+e}}}})()",
            hostile = json!(hostile.to_string())
        ))?
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| "false".to_string());
    check(
        &mut results,
        loaded == "true",
        format!("the hostile document opens through parseDoc ({loaded})"),
    );
    let html = p1
        .evaluate("window.bento.printHtml()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let scan = p1.evaluate(&format!(
        "((src)=>{{const d=new DOMParser().parseFromString(src,'text/html');const all=[...d.querySelectorAll('*')];const onAttrs=all.flatMap((e)=>[...e.attributes].filter((a)=>/^on/i.test(a.name)).map((a)=>`${{e.tagName}}[${{a.name}}]`));const badUrl=all.flatMap((e)=>[...e.attributes].filter((a)=>/^(href|src|xlink:href|action|formaction|data|poster|background)$/i.test(a.name)&&/^\\s*(javascript|vbscript|data:text\\/html)/i.test(a.value)).map((a)=>`${{e.tagName}}[${{a.name}}=${{a.value.slice(0,30)}}]`));return {{scripts:d.querySelectorAll('script').length,onAttrs,badUrl,srcdoc:d.querySelectorAll('[srcdoc]').length,danger:d.querySelectorAll('iframe, frame, object, embed, base, form, link[rel=import]').length,metas:[...d.querySelectorAll('meta[http-equiv]')].map((m)=>`${{m.getAttribute('http-equiv')}}: ${{m.getAttribute('content')}}`),styles:d.querySelectorAll('style').length,text:d.body.textContent,pages:d.querySelectorAll('.t-page').length}}}})({src})",
        src = json!(html)
    ))?;
    let pwned_count = scan["text"]
        .as_str()
        .unwrap_or("")
        .matches("top.__pwned")
        .count();
    check(
        &mut results,
        scan["pages"].as_i64().unwrap_or(0) >= 1 && pwned_count >= 8,
        format!(
            "control: the hostile strings ARE in the printed text ({pwned_count} times, {} page(s)) — rendered, not dropped",
            scan["pages"].as_i64().unwrap_or(0)
        ),
    );
    check(
        &mut results,
        scan["scripts"].as_i64().unwrap_or(-1) == 0,
        format!("no <script> element ({})", scan["scripts"].as_i64().unwrap_or(-1)),
    );
    let on_attrs = scan["onAttrs"].as_array().cloned().unwrap_or_default();
    check(
        &mut results,
        on_attrs.is_empty(),
        format!(
            "no on* attribute{}",
            if on_attrs.is_empty() {
                String::new()
            } else {
                let joined = on_attrs
                    .iter()
                    .take(4)
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(" — {joined}")
            }
        ),
    );
    let bad_urls = scan["badUrl"].as_array().cloned().unwrap_or_default();
    check(
        &mut results,
        bad_urls.is_empty(),
        format!(
            "no javascript:/vbscript:/data:text/html URL{}",
            if bad_urls.is_empty() {
                String::new()
            } else {
                let joined = bad_urls
                    .iter()
                    .take(4)
                    .map(|v| v.as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(" — {joined}")
            }
        ),
    );
    check(
        &mut results,
        scan["srcdoc"].as_i64().unwrap_or(-1) == 0 && scan["danger"].as_i64().unwrap_or(-1) == 0,
        format!(
            "no srcdoc, frame, object, embed, base or form ({}, {})",
            scan["srcdoc"].as_i64().unwrap_or(-1),
            scan["danger"].as_i64().unwrap_or(-1)
        ),
    );
    let metas: Vec<String> = scan["metas"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    check(
        &mut results,
        metas.len() == 1
            && metas
                .first()
                .is_some_and(|meta| meta.to_lowercase().starts_with("content-security-policy: script-src 'none'")),
        format!(
            "the ONLY meta http-equiv is print's own CSP, script-src 'none' — no refresh, no other ({})",
            json!(metas)
        ),
    );
    check(
        &mut results,
        scan["styles"].as_i64().unwrap_or(-1) == 1,
        format!(
            "exactly one <style> — no breakout from the document's CSS ({})",
            scan["styles"].as_i64().unwrap_or(-1)
        ),
    );
    let fired = p1
        .evaluate(&format!(
            "(async(src)=>{{window.__pwned=0;const frame=document.createElement('iframe');frame.style.cssText='position:fixed;right:0;bottom:0;width:1px;height:1px;opacity:0;border:0';document.body.appendChild(frame);const w=frame.contentWindow;w.document.open();w.document.write(src);w.document.close();await new Promise((r)=>setTimeout(r,800));const n=window.__pwned;frame.remove();return n}})({src})",
            src = json!(html)
        ))?
        .as_i64()
        .unwrap_or(-1);
    check(
        &mut results,
        fired == 0,
        format!(
            "run the way print runs it (same-origin frame, document.write, NO CSP): nothing reaches the parent ({fired})"
        ),
    );

    // the same values reaching print WITHOUT parseDoc (a synced op): print's
    // own defences must hold alone
    for (payload_name, payload) in [("</style>", break_value), ("attribute quote", qbreak)] {
        let payload_json = json!(payload).to_string();
        for field in fields {
            let fixture = json!({
                "format": "bento/type", "docId": "doc-sync", "title": "t",
                "footnotes": {"n1": "note"},
                "body": [{"id": "b1", "kind": "para", "text": "p", "notes": [{"id": "n1", "at": 1}]}],
            });
            p1.evaluate(&format!(
                "window.bento.loadDoc({fixture})",
                fixture = json!(fixture.to_string())
            ))?;
            p1.evaluate(&break_field_js(field, &payload_json))?;
            let r = p1.evaluate(
                "(()=>{const d=new DOMParser().parseFromString(window.bento.printHtml(),'text/html');return {scripts:d.querySelectorAll('script').length,styles:d.querySelectorAll('style').length,on:[...d.querySelectorAll('*')].some((e)=>[...e.attributes].some((a)=>/^on/i.test(a.name))),fn:!!d.querySelector('.t-fn')}})()",
            )?;
            check(
                &mut results,
                r["scripts"].as_i64().unwrap_or(-1) == 0
                    && r["styles"].as_i64().unwrap_or(-1) == 1
                    && r["on"].as_bool() != Some(true)
                    && (field != "page.marginBottom" || r["fn"].as_bool() == Some(true)),
                format!(
                    "{field} set by a SYNCED op (no parseDoc) to a {payload_name} breakout still prints inert (scripts {}, styles {}, on* {}, footnote block {})",
                    r["scripts"].as_i64().unwrap_or(-1),
                    r["styles"].as_i64().unwrap_or(-1),
                    r["on"].as_bool().unwrap_or(false),
                    r["fn"].as_bool().unwrap_or(false)
                ),
            );
        }
    }

    // every document value print interpolates into its CSS, ONE AT A TIME
    let base = json!({
        "format": "bento/type", "docId": "doc-field", "title": "t",
        "body": [{"id": "b1", "kind": "para", "text": "p"}],
    });
    for field in fields {
        let mut doc = base.clone();
        match field {
            "type.family" | "type.size" => {
                let key = field.rsplit('.').next().unwrap_or("family");
                doc["type"] = json!({});
                doc["type"][key] = json!(break_value);
            }
            _ => {
                let key = field.rsplit('.').next().unwrap_or("width");
                doc["page"] = json!({});
                doc["page"][key] = json!(break_value);
            }
        }
        p1.evaluate(&format!(
            "window.bento.loadDoc({fixture})",
            fixture = json!(doc.to_string())
        ))?;
        let r = p1.evaluate(
            "(async()=>{const src=window.bento.printHtml();const d=new DOMParser().parseFromString(src,'text/html');window.__pwned=0;const f=document.createElement('iframe');document.body.appendChild(f);f.contentWindow.document.open();f.contentWindow.document.write(src);f.contentWindow.document.close();await new Promise((res)=>setTimeout(res,200));const n=window.__pwned;f.remove();return {scripts:d.querySelectorAll('script').length,styles:d.querySelectorAll('style').length,fired:n}})()",
        )?;
        check(
            &mut results,
            r["scripts"].as_i64().unwrap_or(-1) == 0
                && r["styles"].as_i64().unwrap_or(-1) == 1
                && r["fired"].as_i64().unwrap_or(-1) == 0,
            format!(
                "{field} carrying a </style> breakout stays inside the CSS (scripts {}, styles {}, ran {})",
                r["scripts"].as_i64().unwrap_or(-1),
                r["styles"].as_i64().unwrap_or(-1),
                r["fired"].as_i64().unwrap_or(-1)
            ),
        );
    }
    sealed_boot::close_page(&mut p1);

    // ─────────────────────────────────────── 2. the frame inherits the identity CSP
    println!("\n2. the print frame inherits the identity CSP (Chromium; the same files run on every engine)\n");
    let mut p2 = open_page(&browser, &shell_url, &[])?;
    wait_doc(&mut p2, 15_000)?;
    let real_print = p2
        .evaluate("window.bento.printHtml()")?
        .as_str()
        .unwrap_or("")
        .to_string();
    sealed_boot::close_page(&mut p2);
    fs::write(out_dir.join("printframe-nocsp.html"), harness_html(&real_print, false, false)?)?;
    fs::write(out_dir.join("printframe-csp.html"), harness_html(&real_print, true, false)?)?;
    fs::write(out_dir.join("printframe-ownmeta.html"), harness_html(&real_print, false, true)?)?;
    if emit.is_some() {
        println!(
            "  wrote printframe-nocsp.html, printframe-csp.html and printframe-ownmeta.html to {} — load each in the engine; its title is the verdict JSON",
            out_dir.display()
        );
        return Ok(());
    }
    let verdict = |browser: &Browser, file: &Path| -> io::Result<Value> {
        let mut page = open_page(browser, &sealed_boot::file_url(file)?, &[])?;
        if !sealed_boot::wait_until(&mut page, "document.title !== 'pending'", 10_000)? {
            return Err(invalid("harness verdict never arrived"));
        }
        let title = page.evaluate("document.title")?.as_str().unwrap_or("").to_string();
        sealed_boot::close_page(&mut page);
        serde_json::from_str(&title).map_err(|e| invalid(format!("bad verdict JSON: {e}")))
    };
    let none = verdict(&browser, &out_dir.join("printframe-nocsp.html"))?;
    check(
        &mut results,
        none["script"].as_i64() == Some(1)
            && none["onerror"].as_i64() == Some(1)
            && none["postProcessing"].as_bool() == Some(true),
        format!(
            "control, NO CSP: the frame's inline script AND onerror both run ({none}) — the probes can fire"
        ),
    );
    let with_csp = verdict(&browser, &out_dir.join("printframe-csp.html"))?;
    check(
        &mut results,
        with_csp["script"].as_i64() == Some(0) && with_csp["onerror"].as_i64() == Some(0),
        format!(
            "under the hash-only CSP the frame's inline script and onerror are REFUSED ({with_csp})"
        ),
    );
    check(
        &mut results,
        with_csp["postProcessing"].as_bool() == Some(true),
        "while the parent still reads and rewrites the frame's DOM — print's post-processing works",
    );
    let own = verdict(&browser, &out_dir.join("printframe-ownmeta.html"))?;
    check(
        &mut results,
        own["script"].as_i64() == Some(0)
            && own["onerror"].as_i64() == Some(0)
            && own["postProcessing"].as_bool() == Some(true),
        format!(
            "third layer: with NO parent CSP, print's own meta CSP (script-src 'none') still refuses both ({own})"
        ),
    );

    // ────────────────────────────── 3. the real shell and real printDocument, under CSP
    println!("\n3. the real shell and printDocument under the identity CSP\n");
    let shell = fs::read_to_string(&shell_path)?;
    let execs = executable_scripts(&shell)?;
    let hashes: Vec<String> = execs.iter().map(|script| hash_script(script)).collect();
    let policy = format!(
        "default-src 'none'; script-src {} blob: 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob: https:; media-src data: blob: https:; font-src data: blob:; frame-src https:; object-src 'none'; base-uri 'none'; form-action 'none'; worker-src 'none'",
        hashes.join(" ")
    );
    let served = shell.replacen(
        "<head>",
        &format!("<head><meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", policy.replace('"', "&quot;")),
        1,
    );
    check(
        &mut results,
        served != shell && !execs.is_empty(),
        format!(
            "the shell is served with a hash-only CSP over its {} executable inline script(s)",
            execs.len()
        ),
    );
    let served_path = scratch.join("served.bento.html");
    fs::write(&served_path, &served)?;
    let mut p3 = open_page(&browser, &sealed_boot::file_url(&served_path)?, &[])?;
    let booted = sealed_boot::wait_until(&mut p3, "!!window.bento?.doc", 15_000)?;
    check(&mut results, booted, "the type shell boots under it");
    if booted {
        let real = p3.evaluate(
            "(async()=>{const before=document.querySelectorAll('iframe').length;window.bento.print();await new Promise((r)=>setTimeout(r,300));const frame=[...document.querySelectorAll('iframe')].pop();const fd=frame?.contentDocument;if(!fd)return {frame:false,before};const pages=fd.querySelectorAll('.t-page').length;fd.defaultView.__ran=0;const s=fd.createElement('script');s.textContent='window.__ran = 1';fd.body.appendChild(s);await new Promise((r)=>setTimeout(r,100));return {frame:true,before,pages,ran:fd.defaultView.__ran}})()",
        )?;
        check(
            &mut results,
            real["frame"].as_bool() == Some(true) && real["pages"].as_i64().unwrap_or(0) >= 1,
            format!(
                "the real printDocument builds its frame and the parent reads its DOM ({} page(s))",
                real["pages"].as_i64().unwrap_or(0)
            ),
        );
        check(
            &mut results,
            real["ran"].as_i64().unwrap_or(-1) == 0,
            format!(
                "that frame INHERITS the policy: an inline script put into it is refused (ran={})",
                real["ran"].as_i64().unwrap_or(-1)
            ),
        );
    }
    sealed_boot::close_page(&mut p3);

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!("{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-printframe-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("type printframe checks failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_type_printframe_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-type-printframe-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-type-printframe-browser"));
        assert!(!handles("test-type-printframe-browser-extra"));
    }
}
