// SPDX-License-Identifier: MIT
use super::*;
fn pins(loader: &str) -> Pins {
    Pins {
        loader: release_pins::sha256hex(loader),
        remover: Some(release_pins::sha256hex("remove()")),
        rt: "a".repeat(64),
        rt_css: "b".repeat(64),
        script_src: vec![
            release_pins::csp_hash(loader),
            release_pins::csp_hash("remove()"),
        ],
    }
}
fn violation(url: &str, point: Position, kind: &str) -> Value {
    json!({"method":"Runtime.bindingCalled","params":{"name":BINDING,"payload":json!({"disposition":"enforce","directive":if kind=="eval"{"script-src"}else{"script-src-elem"},"blockedURI":kind,"sourceFile":url,"line":point.line,"column":point.column}).to_string()}})
}
fn log() -> Value {
    json!({"method":"Log.entryAdded","params":{"entry":{"source":"security","level":"error","text":"Executing inline script violates the following Content Security Policy directive"}}})
}
#[test]
fn pins_browser_utf16_spans_and_same_line_foreign_script_are_exact() {
    let loader = "first();\nsecond()";
    let html = format!("<!doctype html>😀<script>{loader}</script><script>other()</script>");
    let p = pins(loader);
    let span = loader_span(&html, &p.script_src[0]).unwrap();
    assert_eq!(
        span.from,
        Position {
            line: 1,
            column: "<!doctype html>😀<script>".encode_utf16().count() + 1
        }
    );
    assert_eq!(span.to, Position { line: 2, column: 9 });
    assert!(within(&span, span.from.line, span.from.column));
    assert!(within(&span, span.to.line, span.to.column));
    assert!(!within(&span, span.to.line, span.to.column + 1));
    let url = "http://127.0.0.1:1/doc.bento.html";
    let report = classify(
        &html,
        &p,
        url,
        vec![
            violation(
                url,
                Position {
                    line: 2,
                    column: span.to.column + 10,
                },
                "inline",
            ),
            log(),
        ],
        0,
    )
    .unwrap();
    assert_eq!(report.expected.len(), 0);
    assert_eq!(report.unexpected.len(), 1);
    assert!(loader_span(
        &format!("<script>{loader}</script><script>{loader}</script>"),
        &p.script_src[0]
    )
    .is_err());
}
#[test]
fn pins_browser_only_one_of_each_loader_fallback_is_excused() {
    let loader = "fallbacks()";
    let html = format!("<script>{loader}</script>");
    let p = pins(loader);
    let span = loader_span(&html, &p.script_src[0]).unwrap();
    let url = "http://127.0.0.1:1/doc.bento.html";
    let report = classify(
        &html,
        &p,
        url,
        vec![
            violation(url, span.from, "inline"),
            violation(url, span.from, "eval"),
            log(),
        ],
        7,
    )
    .unwrap();
    assert_eq!(report.expected.len(), 2);
    assert!(report.unexpected.is_empty());
    assert_eq!(report.clicked, 7);
    let report = classify(
        &html,
        &p,
        url,
        vec![
            violation(url, span.from, "inline"),
            log(),
            violation(url, span.from, "inline"),
            log(),
            violation("blob:other", span.from, "eval"),
        ],
        0,
    )
    .unwrap();
    assert_eq!(report.expected.len(), 1);
    assert_eq!(report.unexpected.len(), 2);
    assert!(
        classify(&html, &p, url, vec![violation(url, span.from, "inline")], 0).is_err(),
        "a lost browser log fails closed"
    );
    assert!(
        classify(&html, &p, url, vec![log()], 0).is_err(),
        "a lost violation binding fails closed"
    );
    let mut malformed = violation(url, span.from, "eval");
    malformed["params"]["payload"] = json!("{}");
    assert!(classify(&html, &p, url, vec![malformed], 0).is_err());
}
#[test]
fn pins_browser_policy_hashes_cannot_inject_sources_or_headers() {
    let mut p = pins("run()");
    assert!(pinned_policy(&p)
        .unwrap()
        .contains("blob: 'wasm-unsafe-eval'"));
    for bad in [
        "unsafe-inline",
        "sha256-bad",
        "sha256-x' 'unsafe-inline",
        "sha256-\r\nanything",
    ] {
        p.script_src = vec![bad.into()];
        assert!(pinned_policy(&p).is_err());
    }
}
#[test]
fn pins_browser_denied_controls_match_legacy_ascii_word_boundaries() {
    let deny = regex::Regex::new(DENY).unwrap();
    for label in [
        "Delete document",
        "SAVE",
        "中文delete中文",
        "Do not publish",
    ] {
        assert!(deny.is_match(label), "{label}");
    }
    for label in ["undeleted", "Show panel", "ſave"] {
        assert!(!deny.is_match(label), "{label}");
    }
}
#[test]
fn pins_browser_real_http_header_and_exact_route() {
    let server =
        http::Server::new("<!doctype html>中文".into(), "script-src 'none'".into()).unwrap();
    let client = reqwest::blocking::Client::new();
    let response = client.get(&server.url).send().unwrap();
    assert_eq!(
        response.headers()["content-security-policy"],
        "script-src 'none'"
    );
    assert_eq!(response.text().unwrap(), "<!doctype html>中文");
    assert_eq!(
        client
            .get(format!("{}other", server.origin))
            .send()
            .unwrap()
            .status(),
        404
    );
}

fn fixture(work: &Work, late: &str, preview: bool) -> PathBuf {
    let output = work.path.join(format!(
        "fixture-{}-{}.html",
        preview,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let preview_source = if preview {
        r#"const pos=h.lastIndexOf('<'+'/body>');h=h.slice(0,pos)+'<div data-bento-preview="1">preview</div><scr'+'ipt data-bento-preview="1">document.querySelectorAll("[data-bento-preview]").forEach(e=>e.remove())<'+'/script>'+h.slice(pos);"#
    } else {
        ""
    };
    let loader = format!(
        r#"window.bento={{doc:JSON.parse(document.getElementById('bento-doc').textContent)}};
try{{const s=document.createElement('script');s.textContent='window.inlineShouldNotRun=1';document.head.append(s);s.remove()}}catch{{}}
try{{new Function('return 1')()}}catch{{}}
document.addEventListener('keydown',e=>{{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='s'){{e.preventDefault();let h='<!doctype html>'+document.documentElement.outerHTML;{preview_source}const a=document.createElement('a');a.download='saved.bento.html';a.href=URL.createObjectURL(new Blob([h],{{type:'text/html'}}));a.click()}}}});
document.getElementById('toggle').onclick=()=>{{window.clicked=(window.clicked||0)+1;{late}}};document.getElementById('dialog').onclick=()=>confirm('Dismiss this test dialog');document.getElementById('delete').onclick=()=>{{throw Error('destructive control must not be clicked')}};
fetch('https://example.invalid/blocked-by-native-proof').catch(()=>{{}});"#
    );
    let html=format!("<!doctype html><meta charset=utf-8><title>Native CSP proof</title><script type=\"application/bento+json\" id=\"bento-doc\">{{\"docId\":\"native-csp-identity\",\"text\":\"retained\"}}</script><script type=\"bento/deflate-b86\" id=\"bento-rt\">runtime</script><script type=\"bento/deflate-b86\" id=\"bento-rt-css\">css</script><body><button id=\"toggle\">Toggle panel</button><button id=\"dialog\">Show dialog</button><button id=\"delete\">Delete document</button><script>{loader}</script></body>");
    fs::write(&output, html).unwrap();
    output
}
#[test]
#[ignore = "requires native Chrome; explicitly run the pins_browser fixture proof"]
fn pins_browser_native_save_csp_controls_and_negative_cases() {
    let work = Work::new().unwrap();
    let shell = fixture(&work, "", true);
    let proof = derive(&shell, false).unwrap();
    assert_eq!(proof.saved_doc_id.as_deref(), Some("native-csp-identity"));
    assert!(proof.pins.remover.is_some());
    assert!(proof.boot.errors.is_empty());
    assert!(proof.boot.unexpected.is_empty());
    assert_eq!(proof.boot.expected.len(), 2);
    assert!(proof.boot.clicked >= 2);
    assert!(proof
        .boot
        .blocked_requests
        .iter()
        .any(|r| r.contains("example.invalid")));
    // A popup belongs to another CDP target. The browser-wide rejecting proxy
    // must prevent it reaching even another loopback listener.
    let trap = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    trap.set_nonblocking(true).unwrap();
    let target = format!("http://{}/blocked-popup", trap.local_addr().unwrap());
    let popup = fixture(&work, &format!("window.open('{}')", target), true);
    let popup_proof = derive(&popup, false).unwrap();
    assert!(
        popup_proof
            .boot
            .blocked_requests
            .iter()
            .any(|u| u == &target),
        "a new popup must reach only the rejecting proxy"
    );
    assert!(
        matches!(trap.accept(),Err(e) if e.kind()==io::ErrorKind::WouldBlock),
        "the popup must never reach the target listener"
    );
    let html = read(&shell).unwrap();
    let modified = work.path.join("same-line-extra.html");
    fs::write(&modified, format!("{html}<script>evil()</script>")).unwrap();
    let report = boot_under_pins(&modified, &proof.pins).unwrap();
    assert!(
        !report.unexpected.is_empty(),
        "a foreign script is not an excused loader fallback"
    );
    let bad=fixture(&work,"const s=document.createElement('script');s.textContent='window.evil=1';document.head.append(s)",true);
    let sentinel = work.path.join("must-not-write-pins.json");
    fs::write(&sentinel, "unchanged").unwrap();
    let result = derive(&bad, false);
    if let Ok(proof) = &result {
        fs::write(&sentinel, proof.pins.to_json().to_string()).unwrap();
    }
    assert!(
        result.is_err(),
        "a second loader-origin inline injection fails the complete derive gate"
    );
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "unchanged");
    let download_failure = work.path.join("download-failure.html");
    fs::write(
        &download_failure,
        read(&shell).unwrap().replace(
            "const a=document.createElement('a')",
            "throw Error('intentional download failure');const a=document.createElement('a')",
        ),
    )
    .unwrap();
    let failed = derive(&download_failure, false);
    if let Ok(proof) = &failed {
        fs::write(&sentinel, proof.pins.to_json().to_string()).unwrap();
    }
    assert!(
        failed.is_err(),
        "a failed real Ctrl+S download must not produce a pins artifact"
    );
    assert_eq!(fs::read_to_string(&sentinel).unwrap(), "unchanged");
    let no_preview = fixture(&work, "", false);
    assert!(derive(&no_preview, false).is_err());
    assert!(derive(&no_preview, true).unwrap().pins.remover.is_none());
    let broken_ui = fixture(&work, "throw Error('intentional UI failure')", true);
    assert!(derive(&broken_ui, false).is_err());
    assert!(
        !derive(&broken_ui, true).unwrap().boot.errors.is_empty(),
        "historic warning semantics are explicit, never applied to new releases"
    );
}
#[test]
#[ignore = "requires Chrome and eight existing HTML artifacts; set BENTOO_PINS_ROOT"]
fn pins_browser_actual_eight_apps_save_and_boot() {
    let root = PathBuf::from(
        std::env::var_os("BENTOO_PINS_ROOT")
            .expect("BENTOO_PINS_ROOT must name an existing built checkout"),
    );
    for app in [
        "slides", "spaces", "dash", "type", "draw", "form", "talk", "mail",
    ] {
        let shell = root.join(format!("{app}/dist-single/bentoo_{app}.bento.html"));
        let proof = derive(&shell, false).unwrap_or_else(|e| panic!("{app}: {e}"));
        assert!(proof.pins.remover.is_some());
        assert!(proof.saved_doc_id.as_ref().is_some_and(|s| !s.is_empty()));
        assert!(proof.boot.errors.is_empty() && proof.boot.unexpected.is_empty());
        assert!(
            proof.boot.clicked > 0,
            "{app} UI controls must actually be exercised"
        );
        println!(
            "{app}: real save+reopen identity, {} designed CSP fallback(s), {} trusted UI clicks",
            proof.boot.expected.len(),
            proof.boot.clicked
        );
    }
}

#[test]
#[ignore = "requires Chrome and built apps; set BENTOO_PINS_ROOT for static preview checks"]
fn pins_browser_title_cards_render_without_scripts() {
    let root = PathBuf::from(std::env::var_os("BENTOO_PINS_ROOT").expect("set BENTOO_PINS_ROOT"));
    let work = Work::new().unwrap();
    let proxy = http::Server::deny().unwrap();
    let browser = Browser::launch_with_proxy(&proxy.addr).unwrap();
    let screenshots = root.join("tools/bentoo-cli/.cache/screenshots");
    fs::create_dir_all(&screenshots).unwrap();
    for app in ["form", "talk", "mail"] {
        let proof = saved_by(
            &root.join(format!("{app}/dist-single/bentoo_{app}.bento.html")),
            false,
        )
        .unwrap();
        let blocks = release_pins::scan_blocks(&proof.html);
        let document: Value = serde_json::from_str(
            blocks
                .iter()
                .find(|b| b.id.as_deref() == Some("bento-doc"))
                .unwrap()
                .text,
        )
        .unwrap();
        let path = work.path.join(format!("{app}.html"));
        fs::write(&path, proof.html.as_bytes()).unwrap();
        let mut page = browser.page().unwrap();
        prepare(&mut page).unwrap();
        page.command(
            "Emulation.setScriptExecutionDisabled",
            json!({"value":true}),
        )
        .unwrap();
        page.command("Page.navigate", json!({"url":file_url(&path).unwrap()}))
            .unwrap();
        page.wait("document.readyState==='complete'").unwrap();
        let state=page.evaluate("(()=>{const p=document.querySelector('div[data-bento-preview]');const c=p?.firstElementChild;return{count:document.querySelectorAll('[data-bento-preview]').length,text:p?.textContent,title:p?.querySelector('h1')?.textContent,plain:p?.querySelectorAll('script,img,iframe,input').length,visible:!!document.elementFromPoint(innerWidth/2,innerHeight/2)?.closest('[data-bento-preview]'),position:c&&getComputedStyle(c).position,live:!!window.bento}})()").unwrap();
        assert_eq!(
            state["count"], 2,
            "{app}: static preview and remover remain when scripts are disabled"
        );
        assert_eq!(
            state["plain"], 0,
            "{app}: title card must contain only text and fixed styling"
        );
        assert_eq!(
            state["visible"], true,
            "{app}: title card must cover the boot splash"
        );
        assert_eq!(state["position"], "fixed");
        assert_eq!(
            state["live"], false,
            "{app}: scripting must actually be disabled"
        );
        let title = document["title"].as_str().unwrap();
        // Current fixtures have short titles; the renderer caps arbitrary titles at 200 UTF-16 units.
        assert!(title.encode_utf16().count() < 200);
        assert_eq!(state["title"], title);
        assert_eq!(
            state["text"],
            format!("bentoo/{app}{title}"),
            "responses and message bodies must not appear in title cards"
        );
        let shot = page
            .command("Page.captureScreenshot", json!({"format":"png"}))
            .unwrap();
        fs::write(
            screenshots.join(format!("{app}-static-preview.png")),
            STANDARD.decode(shot["data"].as_str().unwrap()).unwrap(),
        )
        .unwrap();
        page.command("Page.close", json!({})).unwrap();
    }
    proxy.denied().unwrap();
}
