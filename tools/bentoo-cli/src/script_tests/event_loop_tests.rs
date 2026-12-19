// SPDX-License-Identifier: MIT
//! Controls for the reviewed Node event-loop profile. A rig without it keeps
//! every timer and worker capability forbidden; a rig with it gets real
//! scheduling, the Node 24 global shape and an idle-waiting manual completion,
//! while the network and other workers stay refused.
use super::*;

fn event_loop(
    browser: &Browser,
    stage: &Path,
    code: &str,
    minimum: usize,
    idle_ms: u64,
) -> io::Result<(Value, io::Result<()>)> {
    execute_worker_with_event_loop(
        browser,
        stage,
        code,
        minimum,
        false,
        "UTC",
        EventLoopProfile {
            audit: WorkerAudit {
                terminal_token: None,
                trusted_bootstrap: "",
                audit_token: None,
                reviewed_skip_note: None,
            },
            idle_ms,
        },
    )
}
fn terminal_event_loop(
    browser: &Browser,
    stage: &Path,
    code: &str,
    minimum: usize,
    idle_ms: u64,
) -> io::Result<(Value, io::Result<()>)> {
    let token = terminal_registration_token()?;
    let source = source_entry(code, true, Some(&token))?;
    execute_worker_with_event_loop(
        browser,
        stage,
        &source,
        minimum,
        false,
        "UTC",
        EventLoopProfile {
            audit: WorkerAudit {
                terminal_token: Some(&token),
                trusted_bootstrap: "",
                audit_token: None,
                reviewed_skip_note: None,
            },
            idle_ms,
        },
    )
}
fn ordinary(browser: &Browser, stage: &Path, code: &str) -> io::Result<(Value, io::Result<()>)> {
    execute_worker(browser, stage, code, 1, false)
}

#[test]
fn only_the_reviewed_rigs_declare_the_event_loop_profile() {
    let pure: Vec<_> = TESTS
        .iter()
        .filter(|rig| rig.event_loop.is_some())
        .map(|rig| (rig.name, rig.event_loop))
        .collect();
    assert_eq!(
        pure,
        [("savequeue", Some(15_000)), ("spaces-undo", Some(15_000))]
    );
    assert!(TESTS
        .iter()
        .all(|rig| rig.event_loop.is_none_or(|ms| (1..=60_000).contains(&ms))));
    let sources = crate::source_file_tests::event_loop_profiles();
    assert_eq!(
        sources,
        [
            ("dash-share-dirty", Some(15_000)),
            ("dash-entryparse", Some(15_000)),
            ("dash-datavalid", Some(15_000)),
            ("dash-entry", Some(15_000)),
            ("dash-filterui", Some(15_000)),
            ("dash-menu", Some(15_000)),
            ("savequeue", Some(15_000)),
            ("dash-store", Some(15_000)),
            ("blobs", Some(15_000)),
            ("spaces-undo", Some(15_000)),
            ("ui-tooltip", Some(15_000)),
            ("file-handle", Some(15_000)),
            ("webext-saveas", Some(15_000)),
            ("dash-sync-inbound", Some(15_000)),
            ("anim-elements", Some(15_000)),
            ("sync-show", Some(15_000)),
            ("sync-snapshot-collab", Some(15_000)),
            ("sync-spaces-session", Some(15_000)),
            ("docstore", Some(15_000)),
            ("dash-save-revisions", Some(15_000)),
            ("dash-xlsx-roundtrip", Some(15_000)),
            ("dash-xlsx-edits", Some(15_000)),
            ("dash-xlsx-drawings", Some(15_000)),
            ("dash-surfaces", Some(15_000)),
            ("dash-session-replace", Some(15_000)),
        ]
    );
}

#[test]
#[ignore = "requires native Chrome; explicitly run the event-loop positive and refusal controls"]
fn chrome_event_loop_controls() {
    let stage = frontend::Stage::new().unwrap();
    let browser = Browser::launch().unwrap();
    let ordered = "let checks=1,failures=0;const order=[];setTimeout(()=>{order.push('a');checks++},40);setTimeout(()=>{order.push('b')},10);await new Promise(r=>setTimeout(r,60));if(order.join()!=='b,a')failures++;__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, ordered, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 2);

    // A timer that throws after the manual completion is an uncaught error.
    let late = "let checks=1,failures=0;setTimeout(()=>{throw Error('late original error')},150);__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, late, 1, 3000).unwrap();
    assert!(verdict.is_err(), "{result}");
    assert!(
        result["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["error"]
                .as_str()
                .is_some_and(|e| e.contains("late original error"))),
        "{result}"
    );

    // The queue is drained to idle, but counters are the ones at completion.
    let pending =
        "let checks=1,failures=0;setTimeout(()=>{checks++},120);__bentooDone({checks,failures})";
    let started = std::time::Instant::now();
    let (result, verdict) = event_loop(&browser, &stage.path, pending, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 1);
    assert!(started.elapsed() >= std::time::Duration::from_millis(100));

    // A cleared timer does not hold the rig open.
    let cleared = "let checks=1,failures=0;const id=setTimeout(()=>{failures++},5000);clearInterval(id);__bentooDone({checks,failures})";
    let started = std::time::Instant::now();
    let (result, verdict) = event_loop(&browser, &stage.path, cleared, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));

    // A live interval is never idle, exactly as it would keep Node alive.
    let interval = "let checks=1,failures=0;setInterval(()=>{},10);__bentooDone({checks,failures})";
    let started = std::time::Instant::now();
    let (result, verdict) = event_loop(&browser, &stage.path, interval, 1, 400).unwrap();
    assert!(verdict.is_err(), "{result}");
    assert!(
        result["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["error"]
                .as_str()
                .is_some_and(|e| e.contains("never became idle"))),
        "{result}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(5));

    // The original Node 24 global shape, not a browser worker's. Feature
    // detection is by `typeof`, as the rigs write it, and it is `globalThis`
    // that Node 24 actually has: `self` is absent there too.
    let shape = "let checks=0,failures=0;for(const n of ['XMLHttpRequest','EventSource','WebTransport','Worker','importScripts','requestAnimationFrame','requestIdleCallback','indexedDB','caches','location','self','localStorage','sessionStorage']){checks++;if(typeof globalThis[n]!=='undefined')failures++}checks++;if(typeof BroadcastChannel!=='function')failures++;checks++;if(typeof MessageChannel!=='function')failures++;__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, shape, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 15);
    // A pure rig is measured under the same Node runtime, so the browser-only
    // storage and worker-global bindings are absent there too. The refused
    // network and worker capabilities stay defined on purpose: a pure rig that
    // reaches one must fail loudly, not take a different branch.
    let pure_shape = "let checks=0,failures=0;for(const n of ['indexedDB','caches','location','self','localStorage','sessionStorage']){checks++;if(typeof globalThis[n]!=='undefined')failures++}__bentooDone({checks,failures})";
    let (result, verdict) = ordinary(&browser, &stage.path, pure_shape).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 6);
    // …and a rig may still install its own in-process fake over an absent
    // binding, exactly as it does under Node.
    let replaced = "let checks=0,failures=0;globalThis.indexedDB={open(){}};checks++;if(typeof globalThis.indexedDB!=='object')failures++;globalThis.location={href:'x'};checks++;if(globalThis.location.href!=='x')failures++;checks++;if(typeof globalThis.self!=='undefined')failures++;__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, replaced, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["results"][0]["checks"], 3);

    // Real channels work, as the Node globals do.
    let channel = "let checks=1,failures=0;const {port1,port2}=new MessageChannel();port1.onmessage=()=>__bentooDone({checks,failures});port2.postMessage(1)";
    let (result, verdict) = event_loop(&browser, &stage.path, channel, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    let broadcast = "let checks=1,failures=0;const ch=new BroadcastChannel('bentoo-event-loop-control');ch.close();__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, broadcast, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");

    // The network itself stays refused.
    let network = "let checks=1,failures=0;try{fetch('https://example.org/')}catch{};__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, network, 1, 3000).unwrap();
    assert!(verdict.is_err(), "{result}");
    // …while a rig's own in-process fake is an ordinary writable global.
    let fake = "let checks=1,failures=0;globalThis.fetch=async()=>new Response('fake');const r=await fetch('x');if(await r.text()!=='fake')failures++;__bentooDone({checks,failures})";
    let (result, verdict) = event_loop(&browser, &stage.path, fake, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");

    // An approved terminal exit stays immediate, whatever timers remain.
    let exit = "let checks=2,failures=0;setTimeout(()=>{},5000);process.exit(failures ? 1 : 0);";
    let started = std::time::Instant::now();
    let (result, verdict) = terminal_event_loop(&browser, &stage.path, exit, 1, 3000).unwrap();
    assert!(verdict.is_ok(), "{result}");
    assert_eq!(result["terminalExits"][0]["checks"], 2);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));

    // A repeated manual completion is reported, never silently replaced.
    let repeated = "let checks=1,failures=0;__bentooDone({checks,failures});setTimeout(()=>__bentooDone({checks,failures}),30)";
    let (result, verdict) = event_loop(&browser, &stage.path, repeated, 1, 3000).unwrap();
    assert!(verdict.is_err(), "{result}");
    assert_eq!(result["results"].as_array().unwrap().len(), 2);

    // Without the profile the previous refusals are unchanged.
    let (result, verdict) = ordinary(&browser, &stage.path, ordered).unwrap();
    assert!(verdict.is_err(), "{result}");
    assert!(result["results"][0]["error"]
        .as_str()
        .is_some_and(|e| e.contains("forbidden in pure source rig: setTimeout")));
    let stub = "let checks=1,failures=0;try{new BroadcastChannel('x')}catch{};__bentooDone({checks,failures})";
    let (result, verdict) = ordinary(&browser, &stage.path, stub).unwrap();
    assert!(verdict.is_err(), "{result}");
    let kept = "let checks=1,failures=0;if(typeof BroadcastChannel!=='function'||typeof MessageChannel!=='function')throw Error('previous default shape changed');__bentooDone({checks,failures})";
    let (result, verdict) = ordinary(&browser, &stage.path, kept).unwrap();
    assert!(verdict.is_ok(), "{result}");
}
