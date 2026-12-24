// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/draw's real Rust routing browser check.
//! A pinned, type-erased TypeScript router oracle and golden fixtures drive
//! the packaged draw shell over CDP; no Playwright, Node or JS host process runs.
use crate::browser::{Browser, Page};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-draw-rust-routing-browser.mjs";
const PIN: &str = "2252470eadce98d2b2037c53fd740a741f6655afe9c65df2d5ab3c918203759d";
const GOLDEN: &str = "scripts/lib/draw-golden.mjs";
const GOLDEN_PIN: &str = "40855e2468c0b2a802f5bcc2766c56e50a7bef8420ff8a98b14a6a8e0d5b5bd9";
const SHELL: &str = "draw/dist-single/bentoo_draw.bento.html";
const ORACLES: [(&str, &str); 5] = [
    (
        "kernel/src/geom.ts",
        "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
    ),
    (
        "draw/src/msg.ts",
        "5ca4dd15d93fe212f9f9338c8d75b25f88e55f5b5eefe4412ce8cd162f104ac5",
    ),
    (
        "draw/src/kinds.ts",
        "6d1f96a4c570dcc037109484fd2976667d8609d46bda42332cef3ff9c9be6dd3",
    ),
    (
        "draw/src/router-compat.ts",
        "55ada1a61c661475d6d45a108cb4e3ec917d4372353c6c791540fe30f104973d",
    ),
    (
        "draw/src/router2-compat.ts",
        "5cbdab620bc647443bd5be0d54a114b16c4a2391a97070fcd7a50fbb4a7642db",
    ),
];
const PROBE: &str = r##"window.__routingProof={modules:0,completed:0,queries:0,anchors:0,maxBytes:0,failed:[]};
const module=WebAssembly.Module,instance=WebAssembly.Instance;
WebAssembly.Module=new Proxy(module,{construct(target,args){window.__routingProof.modules++;return Reflect.construct(target,args)}});
WebAssembly.Instance=new Proxy(instance,{construct(target,args){
  const real=Reflect.construct(target,args),exports={...real.exports};
  if(typeof exports.bentoo_dispatch==='function'){
    const dispatch=exports.bentoo_dispatch;
    exports.bentoo_dispatch=(ptr,length)=>{
      const decoder=new TextDecoder();
      const request=JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer,ptr,length)));
      const result=dispatch(ptr,length);
      if(request.op.startsWith('draw.routing.')){
        const reply=JSON.parse(decoder.decode(new Uint8Array(exports.memory.buffer,result,exports.bentoo_result_len())));
        const proof=window.__routingProof;
        proof.maxBytes=Math.max(proof.maxBytes,length);
        if(!reply.ok)proof.failed.push(reply);
        if(reply.route)proof.completed++;
        if(reply.need)proof.queries++;
        if(request.op==='draw.routing.anchor')proof.anchors++;
      }
      return result;
    };
  }
  return new Proxy(real,{get(target,property){return property==='exports'?exports:Reflect.get(target,property,target)}});
}});"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn pin(content: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(content.replace("\r\n", "\n").as_bytes())
    )
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}

fn eq(
    results: &mut Vec<(bool, String)>,
    got: impl Into<Value>,
    want: impl Into<Value>,
    message: impl Into<String>,
) {
    let got = got.into();
    let want = want.into();
    let message = message.into();
    let ok = got == want;
    let note = if ok {
        message
    } else {
        format!("{message} (got {got}, want {want})")
    };
    check(results, ok, note);
}

fn oracle(root: &Path) -> io::Result<String> {
    let import_re = regex::Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##)
        .map_err(invalid)?;
    let mut parts = vec!["(()=>{".to_string()];
    for (relative, expected) in ORACLES {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != *expected {
            return Err(invalid(format!(
                "{relative}: pinned draw routing oracle changed; review before updating its pin"
            )));
        }
        let stripped = crate::webext_id::strip::erase(&source, relative)?;
        let cleaned = import_re.replace_all(&stripped, "");
        let cleaned = cleaned
            .lines()
            .filter(|line| !line.starts_with("export type ") && !line.starts_with("export {"))
            .map(|line| line.replacen("export ", "", 1))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(cleaned);
    }
    parts.push("window.__legacyRoute=routeEdge})();".to_string());
    Ok(parts.join("\n"))
}

fn golden(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(GOLDEN))?;
    if pin(&source) != GOLDEN_PIN {
        return Err(invalid(
            "draw golden fixture changed; review its complete body before updating the pin",
        ));
    }
    let cleaned = Regex::new(r"(?m)^export ")
        .map_err(invalid)?
        .replace_all(&source, "");
    Ok(format!("(()=>{{{cleaned}\nreturn GOLDEN}})()"))
}

fn approve(root: &Path) -> io::Result<String> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "draw Rust routing original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("draw packaged shell is missing; build it with bentoo build --app draw")
    })?;
    let url =
        reqwest::Url::from_file_path(&shell).map_err(|_| invalid("invalid packaged shell path"))?;
    Ok(url.to_string())
}

fn blocked(page: &mut Page) -> Vec<String> {
    let fulfilled = page.take_mock_log();
    page.take_events()
        .into_iter()
        .filter(|event| event["method"] == "Fetch.requestPaused")
        .filter_map(|event| event["params"]["request"]["url"].as_str().map(String::from))
        .filter(|u| {
            (u.starts_with("http://") || u.starts_with("https://")) && !fulfilled.contains(u)
        })
        .collect()
}

pub fn handles(command: &str) -> bool {
    command == "test-draw-rust-routing-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let shell_url = approve(root)?;
    let oracle = oracle(root)?;
    let golden = golden(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1440,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":PROBE}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":shell_url}))?;
    page.wait("!!window.bento?.doc && !!window.bentoo?.runtime")?;
    let initial =
        page.evaluate("({id:bento.doc.docId,info:bentoo.runtime,proof:window.__routingProof})")?;
    eq(
        &mut results,
        initial["info"]["backend"].clone(),
        "rust-wasm",
        "real packaged app owns a Rust runtime",
    );
    let features = initial["info"]["features"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    check(
        &mut results,
        features.contains(&json!("connector-routing-1"))
            && features.contains(&json!("connector-routing-2")),
        format!("both connector routing rules are declared ({features:?})"),
    );
    check(
        &mut results,
        initial["proof"]["completed"].as_u64().unwrap_or(0) > 0,
        "startup Canvas actually completed Rust routing",
    );
    page.evaluate(&oracle)?;
    let count = page
        .evaluate(&format!("window.__golden={golden};window.__golden.length"))?
        .as_u64()
        .ok_or_else(|| invalid("golden fixture has no length"))?;
    let doc_id = initial["id"]
        .as_str()
        .ok_or_else(|| invalid("document has no docId"))?;

    for router in [1, 2] {
        for index in 0..count {
            let actual = page.evaluate(&format!(
                r#"(async()=>{{
                  const fixture=window.__golden[{index}];
                  const shapes=fixture.shapes.filter(s=>s.kind!=='edge');
                  const edges=fixture.shapes.filter(s=>s.kind==='edge');
                  const expected=edges.map(e=>window.__legacyRoute(e,id=>shapes.find(s=>s.id===id),{router},()=>shapes));
                  bento.loadDoc(JSON.stringify({{format:'bento/draw',version:1,docId:'must-not-replace-live-id',title:'Routing proof',router:{router},pages:[{{id:'proof',name:'Page 1',shapes:fixture.shapes}}]}}));
                  await new Promise(resolve=>requestAnimationFrame(resolve));
                  const before=window.__routingProof.completed;
                  const routes=bento.store.page.shapes.filter(s=>s.kind==='edge').map(e=>bento.canvas.routeOf(e));
                  const svg=bento.exportSvg();
                  const saved=await bento.file();
                  return {{name:fixture.name,edges:edges.length,routes,expected,svg,id:bento.doc.docId,completed:window.__routingProof.completed-before,saved:saved.length}};
                }})()"#
            ))?;
            let name = actual["name"].as_str().unwrap_or("");
            eq(
                &mut results,
                actual["routes"].clone(),
                actual["expected"].clone(),
                format!("built Canvas rule {router}: {name}"),
            );
            eq(
                &mut results,
                actual["id"].clone(),
                doc_id,
                "routing leaves document identity intact",
            );
            let expected = actual["expected"].as_array().cloned().unwrap_or_default();
            let svg = actual["svg"].as_str().unwrap_or("");
            let in_svg = expected
                .iter()
                .all(|route| route["d"].as_str().is_some_and(|d| svg.contains(d)));
            check(
                &mut results,
                in_svg,
                format!("SVG export follows the same route: rule {router}, {name}"),
            );
            let edge_count = actual["edges"].as_u64().unwrap_or(0);
            check(
                &mut results,
                actual["completed"].as_u64().unwrap_or(0) >= edge_count
                    && actual["saved"].as_u64().unwrap_or(0) > 10000,
                format!(
                    "saved first-page Scene routes through Rust: rule {router}, {} ({} dispatches, {} saved bytes)",
                    name,
                    actual["completed"],
                    actual["saved"]
                ),
            );
        }
    }

    let final_proof = page.evaluate("window.__routingProof")?;
    eq(
        &mut results,
        final_proof["modules"].clone(),
        1,
        "routing reuses the single own draw WASM",
    );
    eq(
        &mut results,
        final_proof["failed"].clone(),
        json!([]),
        "all actual routing dispatches completed without fallback errors",
    );
    check(
        &mut results,
        final_proof["queries"].as_u64().unwrap_or(0) > 0
            && final_proof["maxBytes"].as_u64().unwrap_or(u64::MAX) < 512 * 1024,
        format!(
            "bounded exact Near callback projection was exercised ({} queries, max {} bytes)",
            final_proof["queries"], final_proof["maxBytes"]
        ),
    );
    // Drain the CDP event pump briefly so any late network attempt is observed.
    page.evaluate("new Promise(r=>setTimeout(r,100))")?;
    let requests = blocked(&mut page);
    let errors = page
        .take_events()
        .into_iter()
        .filter(|event| event["method"] == "Runtime.exceptionThrown")
        .map(|event| event["params"]["exceptionDetails"].to_string())
        .collect::<Vec<_>>();
    eq(
        &mut results,
        requests,
        json!([]),
        "no HTTP request at boot, routing, export or save",
    );
    eq(&mut results, errors, json!([]), "no browser error");
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-draw-rust-routing-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
