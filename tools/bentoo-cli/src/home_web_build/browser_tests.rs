// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::rand_core::OsRng,
};
use serde_json::{json, Value};
use std::{fs, path::Path};
fn frame_session(page: &mut crate::browser::Page, origin: &str) -> String {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let targets = page.command("Target.getTargets", json!({})).unwrap();
        if let Some(target) = targets["targetInfos"].as_array().unwrap().iter().find(|t| {
            t["type"] == "iframe" && t["url"].as_str().is_some_and(|u| u.starts_with(origin))
        }) {
            return page
                .command(
                    "Target.attachToTarget",
                    json!({"targetId":target["targetId"],"flatten":false}),
                )
                .unwrap()["sessionId"]
                .as_str()
                .unwrap()
                .into();
        }
        assert!(
            std::time::Instant::now() < until,
            "no actual cross-site iframe target; UI {:?}",
            page.evaluate("document.body.innerText.slice(0,1200)")
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
fn frame_eval(page: &mut crate::browser::Page, session: &str, expression: &str) -> Value {
    page.command("Target.sendMessageToTarget",json!({"sessionId":session,"message":json!({"id":71,"method":"Runtime.evaluate","params":{"expression":expression,"returnByValue":true,"awaitPromise":true}}).to_string()})).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        page.evaluate("true").unwrap();
        for event in page.take_events() {
            assert!(
                event["method"] != "Fetch.requestPaused"
                    && event["method"] != "Runtime.exceptionThrown",
                "actual page network/exception event: {event}"
            );
            if event["method"] == "Target.receivedMessageFromTarget"
                && event["params"]["sessionId"] == session
            {
                let frame: Value =
                    serde_json::from_str(event["params"]["message"].as_str().unwrap()).unwrap();
                if frame["id"] == 71 {
                    assert!(
                        frame.get("error").is_none()
                            && frame["result"].get("exceptionDetails").is_none(),
                        "actual iframe evaluation failed: {frame}"
                    );
                    return frame["result"]["result"]["value"].clone();
                }
            }
        }
        assert!(
            std::time::Instant::now() < until,
            "actual iframe evaluation timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
fn frame_ready(page: &mut crate::browser::Page, session: &str) -> Value {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if frame_eval(
            page,
            session,
            "!!(window.bento?.doc&&window.bento?.serialize&&window.bento?.loadDoc)",
        ) == true
        {
            return frame_eval(
                page,
                session,
                "({id:bento.doc.docId,title:bento.doc.title,origin:self.origin})",
            );
        }
        assert!(
            std::time::Instant::now() < until,
            "actual iframe did not boot the original signed shell"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
fn sign(key: &SigningKey, payload: &str) -> Vec<u8> {
    let sig: Signature = key.sign(payload.as_bytes());
    serde_json::to_vec(&json!({"payload":payload,"sig":STANDARD.encode(sig.to_bytes())})).unwrap()
}
fn doc(html: &str) -> Value {
    let re = regex::Regex::new(concat!(
        r#"(?s)<script[^>]*id="bento-doc"[^>]*>(.*?)</scr"#,
        r#"ipt>"#
    ))
    .unwrap();
    serde_json::from_str(re.captures(html).unwrap()[1].trim()).unwrap()
}
#[test]
#[ignore = "requires native Chrome, original signed shell fixtures and verified native Go esbuild"]
fn home_actual_library_frame_save_and_offline_browser() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let stage =
        crate::deck_assets::owned_stage(&std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let deployment = stage.path.join("deployment");
    fs::create_dir(&deployment).unwrap();
    fs::create_dir(deployment.join("library")).unwrap();
    fs::create_dir(deployment.join("frame")).unwrap();
    let server =
        crate::home_web_serve::start(&root, &crate::home_web_serve::Options::new(&deployment))
            .unwrap();
    let key = SigningKey::random(&mut OsRng);
    let point = key.verifying_key().to_encoded_point(false);
    let public = json!({"kty":"EC","crv":"P-256","x":URL_SAFE_NO_PAD.encode(point.x().unwrap()),"y":URL_SAFE_NO_PAD.encode(point.y().unwrap())});
    let keyfile = stage.path.join("public-test-key.json");
    fs::write(&keyfile, public.to_string()).unwrap();
    let original: Value = serde_json::from_slice(
        &inputs::read(
            &root.join("home/web/fixtures/slides-1.3.0/history.json"),
            4 * 1024 * 1024,
        )
        .unwrap(),
    )
    .unwrap();
    let history = stage.path.join("history-test.json");
    fs::write(&history, sign(&key, original["payload"].as_str().unwrap())).unwrap();
    let options = Options {
        dev: true,
        key: Some(keyfile),
        histories: vec![history],
        library_origin: Some(server.library.clone()),
        frame_origin: Some(server.frame.clone()),
        release_base: Some(format!("{}/releases/", server.release)),
        ..Options::default()
    };
    let mut unbranded = build::Prepared::new(&root, &options, false).unwrap();
    let original_output = unbranded.render(false).unwrap();
    let args = vec![
        "--dev".into(),
        "--library-origin".into(),
        server.library.clone(),
        "--frame-origin".into(),
        server.frame.clone(),
        "--release-base".into(),
        format!("{}/releases/", server.release),
        "--history".into(),
        "/inputs/history-0".into(),
        "--key".into(),
        "/inputs/key".into(),
    ];
    oracle::compare(&mut unbranded, &original_output, &args).unwrap();
    drop(unbranded);
    let mut built = build::Prepared::new(&root, &options, true).unwrap();
    let output = built.render(true).unwrap();
    let labels = String::from_utf8(output.files["library/404.html"].clone()).unwrap();
    assert_eq!(labels.matches("bentoo/home").count(), 2);
    assert!(!labels.contains("bento/home"));
    for bundle in &output.bundles {
        for input in &bundle.inputs {
            if input.path == "home/web/src/verify.ts" {
                assert_ne!(Some(input.staged_sha256.clone()), input.source_sha256)
            } else if let Some(source) = &input.source_sha256 {
                assert_eq!(
                    &input.staged_sha256, source,
                    "unexpected source branding change at {}",
                    input.path
                )
            }
        }
    }
    for (path, bytes) in &output.files {
        fs::write(deployment.join(path), bytes).unwrap();
    }
    built.recheck().unwrap();
    server
        .files
        .set(
            "/releases/home/status.json",
            sign(
                &key,
                &json!({"app":"bento-home-status","seq":1,"withdrawn":[]}).to_string(),
            ),
        )
        .unwrap();
    let shell = inputs::text(
        &inputs::read(
            &root.join("home/web/fixtures/slides-1.3.0/Bento_Slides.bento.html"),
            16 * 1024 * 1024,
        )
        .unwrap(),
    )
    .unwrap();
    let browser = crate::browser::Browser::launch().unwrap();
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    // Every HTTPS request is refused before it leaves Chrome. All product HTTP
    // origins below are newly created loopback servers and are recorded natively.
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    let init = format!(
        r#"(()=>{{
 try{{localStorage.setItem('bento-offline','on')}}catch{{}}
 if(location.hostname==='127.0.0.1'){{
  window.__ownedHtml={};window.__ownedSaved=[];window.__homeProbes=[];window.__homeCsp=[];
  addEventListener('securitypolicyviolation',e=>__homeCsp.push(e.violatedDirective));
  addEventListener('message',e=>{{if(e.data?.kind==='native-home-probe')__homeProbes.push(e.data)}});
  window.showOpenFilePicker=async()=>[{{kind:'file',name:'owned.bento.html',getFile:async()=>new File([__ownedHtml],'owned.bento.html',{{type:'text/html'}}),queryPermission:async()=>'granted',requestPermission:async()=>'granted',createWritable:async()=>{{let text='';return{{write:async b=>{{text+=typeof b==='string'?b:await b.text()}},close:async()=>{{__ownedSaved.push(text);__ownedHtml=text}}}}}}}}];
 }}
 }})()"#,
        json!(shell)
    );
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":init}),
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":format!("{}/",server.library)}),
    )
    .unwrap();
    page.wait("document.documentElement?.getAttribute('data-bento-status')==='current'")
        .unwrap();
    page.wait("document.documentElement?.getAttribute('data-bento-sw')==='registered'")
        .unwrap();
    page.evaluate("(async()=>{await navigator.serviceWorker.ready;return true})()")
        .unwrap();
    page.evaluate("document.getElementById('file').click();true")
        .unwrap();
    let session = frame_session(&mut page, &server.frame);
    let first = frame_ready(&mut page, &session);
    assert_eq!(
        first["origin"], "null",
        "the actual document must stay sandboxed and opaque"
    );
    assert!(first["id"].as_str().is_some_and(|s| !s.is_empty()));
    let saved_status=frame_eval(&mut page,&session,"(async()=>{const d=JSON.parse(JSON.stringify(bento.doc));d.title='owned native save';bento.loadDoc(JSON.stringify(d));const h=await showSaveFilePicker({id:'bento-doc',suggestedName:'owned.bento.html'});const w=await h.createWritable();await w.write(new Blob([bento.serialize()],{type:'text/html'}));await w.close();return true})()");
    assert_eq!(saved_status, true);
    page.wait("__ownedSaved.length===1").unwrap();
    let saved = page.evaluate("__ownedSaved[0]").unwrap();
    let saved_doc = doc(saved.as_str().unwrap());
    assert_eq!(saved_doc["docId"], first["id"]);
    assert_eq!(saved_doc["title"], "owned native save");
    page.evaluate("document.getElementById('close').click();__homeProbes=[];document.getElementById('file').click();true").unwrap();
    let reopened_session = frame_session(&mut page, &server.frame);
    let reopened = frame_ready(&mut page, &reopened_session);
    assert_eq!(reopened["id"], first["id"]);
    assert_eq!(reopened["title"], "owned native save");
    assert_eq!(page.evaluate("__homeCsp").unwrap(), json!([]));
    assert_eq!(
        page.evaluate("__nativeBlockedWebSockets").unwrap(),
        json!([])
    );
    page.evaluate("document.getElementById('close').click();true")
        .unwrap();
    page.command("Page.reload", json!({})).unwrap();
    page.wait("!!navigator.serviceWorker.controller").unwrap();
    page.wait("document.documentElement?.getAttribute('data-bento-status')==='current'")
        .unwrap();
    let cache=page.evaluate("(async()=>({keys:await caches.keys(),paths:await Promise.all((await (await caches.open((await caches.keys())[0])).keys()).map(r=>new URL(r.url).pathname))}))()").unwrap();
    assert_eq!(cache["keys"], json!([output.info["offline"]["cache"]]));
    assert_eq!(cache["paths"].as_array().unwrap().len(), 4);
    page.command(
        "Network.emulateNetworkConditions",
        json!({"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}),
    )
    .unwrap();
    page.command("Page.reload", json!({})).unwrap();
    page.wait("document.title.includes('bentoo')&&document.getElementById('file')!==null")
        .unwrap();
    let offline = page
        .evaluate("({online:navigator.onLine,worker:!!navigator.serviceWorker.controller})")
        .unwrap();
    assert_eq!(offline, json!({"online":false,"worker":true}));
    for observation in server.observations().unwrap() {
        assert_eq!(observation.method, "GET");
        assert!(!observation.target.contains("owned native save"));
        assert!(!observation
            .raw_headers
            .iter()
            .any(|(_, v)| v.contains("owned native save")));
    }
    assert!(
        !page
            .take_events()
            .iter()
            .any(|e| e["method"] == "Fetch.requestPaused"),
        "unexpected external request from the local browser fixture"
    );
}
