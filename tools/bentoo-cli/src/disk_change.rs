// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the real-browser outside-edit guard check.
//! A pinned, type-erased kernel save.ts closure runs in a fulfilled secure
//! origin, with real FileSystemFileHandles driven over CDP; no Node or Playwright.
use crate::browser::Browser;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = "scripts/test-disk-change-browser.mjs";
const PIN: &str = "02de380cb7b60e5f2a43275c28a5adb16067c89e577dcfb7f85ecfaca0de7d0f";
const ORIGIN: &str = "https://disk-change.test/d.bento.html";
const ORACLES: [(&str, &str); 5] = [
    (
        "kernel/src/brand.ts",
        "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
    ),
    (
        "kernel/src/storage.ts",
        "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
    ),
    (
        "kernel/src/app.ts",
        "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
    ),
    (
        "kernel/src/net.ts",
        "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
    ),
    (
        "kernel/src/save.ts",
        "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
    ),
];
const EXERCISE: &str = r#"(async()=>{
  const m=globalThis.__save
  const root=await navigator.storage.getDirectory()
  const h=await root.getFileHandle('d.bento.html',{create:true})
  const w0=await h.createWritable();await w0.write('<html>start');await w0.close()
  const other=await root.getFileHandle('d.bento.html')
  const outside=async(text)=>{const w=await other.createWritable();await w.write(text);await w.close()}
  const disk=async()=>(await h.getFile()).text()
  const sleep=(ms)=>new Promise(res=>setTimeout(res,ms))
  const attempt=async(html)=>{try{await m.writeUpdatedFile(html);return 'written'}catch(e){return e?.name??String(e)}}
  let events=0
  m.onFileChangedOnDisk(()=>events++)
  m.adoptFileHandle(h)
  await sleep(20)

  const res={}
  const own=[]
  for(let i=0;i<40;i++)own.push(await attempt('<html>mine '+'x'.repeat(i%4)))
  res.ownSequential=own.every(x=>x==='written')
  res.ownConcurrent=(await Promise.all([attempt('a'),attempt('bb'),attempt('ccc'),attempt('dddd')])).every(x=>x==='written')
  res.eventsAfterOwn=events

  await sleep(20)
  await outside('<html>edited elsewhere')
  res.afterOutside=await attempt('<html>clobber')
  res.diskAfterOutside=await disk()
  res.eventsAfterOutside=events
  res.stillStopped=await attempt('<html>autosave')

  await m.keepMineOverDisk()
  res.keepMine=await attempt('<html>mine, deliberately')
  res.diskAfterKeep=await disk()
  res.afterKeepOwn=await attempt('<html>mine again')

  await sleep(20)
  await outside('<html>same len!')
  res.sameSize=await attempt('<html>ours 12345')
  res.diskAfterSameSize=await disk()

  const loaded=await m.readDiskVersion()
  res.loaded=loaded.html
  loaded.accept()
  res.afterAccept=await attempt('<html>after load')
  res.events=events
  return res
})()"#;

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

fn bundle(root: &Path) -> io::Result<String> {
    let import_re = regex::Regex::new(r##"(?m)^import\b[\s\S]*?from\s*['"][^'"]+['"];?\s*"##)
        .map_err(invalid)?;
    let mut parts = vec!["(()=>{".to_string()];
    for (relative, expected) in ORACLES {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != *expected {
            return Err(invalid(format!(
                "{relative}: pinned kernel save oracle changed; review before updating its pin"
            )));
        }
        let stripped = crate::webext_id::strip::erase(&source, relative)?;
        let cleaned = import_re.replace_all(&stripped, "");
        let cleaned = cleaned
            .lines()
            .map(|line| line.replacen("export ", "", 1))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(cleaned);
    }
    parts.push(
        "globalThis.__save={writeUpdatedFile,onFileChangedOnDisk,adoptFileHandle,keepMineOverDisk,readDiskVersion}})();"
            .into(),
    );
    Ok(parts.join("\n"))
}

pub fn handles(command: &str) -> bool {
    command == "test-disk-change-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    let source = fs::read_to_string(root.join(SOURCE))?;
    if pin(&source) != PIN {
        return Err(invalid(
            "disk change original source changed; review its complete body before updating the pin",
        ));
    }
    let script = bundle(root)?;
    let browser = Browser::launch()?;
    let mut results = vec![];

    let mut page = browser.page()?;
    page.set_accept_dialogs(true);
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":script}),
    )?;
    page.set_mock_routes(vec![(
        "https://disk-change.test/".into(),
        200,
        "text/html; charset=utf-8".into(),
        b"<!doctype html><script id=\"bento-doc\" type=\"application/json\">{}</script>".to_vec(),
    )])?;
    match page.command("Page.navigate", json!({"url":ORIGIN})) {
        Ok(nav) if nav["errorText"].is_null() => {}
        Ok(nav) => return Err(invalid(format!("navigation failed: {}", nav["errorText"]))),
        Err(error) => return Err(error),
    }
    page.wait("!!globalThis.__save")?;
    let result = match page.evaluate(EXERCISE) {
        Ok(value) => value,
        Err(error) => {
            check(&mut results, false, format!("threw: {error}"));
            let passed = results.iter().filter(|(ok, _)| *ok).count();
            println!("\n{passed}/{} checks passed", results.len());
            return Err(invalid("disk change browser check threw"));
        }
    };
    check(
        &mut results,
        result["ownSequential"] == true,
        "40 consecutive own writes through a real handle: none refused",
    );
    check(
        &mut results,
        result["ownConcurrent"] == true,
        "4 concurrent own writes: none refused",
    );
    check(
        &mut results,
        result["eventsAfterOwn"] == 0,
        "no event after our own writes",
    );
    check(
        &mut results,
        result["afterOutside"] == "FileChangedOnDiskError",
        "a write after another handle rewrote the file is refused",
    );
    check(
        &mut results,
        result["diskAfterOutside"] == "<html>edited elsewhere",
        "the other program's edit is still on disk",
    );
    check(
        &mut results,
        result["eventsAfterOutside"] == 1,
        "the event fired once",
    );
    check(
        &mut results,
        result["stillStopped"] == "FileChangedOnDiskError",
        "writes stay stopped until the author chooses",
    );
    check(
        &mut results,
        result["keepMine"] == "written" && result["diskAfterKeep"] == "<html>mine, deliberately",
        "keep-mine: one deliberate overwrite",
    );
    check(
        &mut results,
        result["afterKeepOwn"] == "written",
        "then our own writes continue without a false alarm",
    );
    check(
        &mut results,
        result["sameSize"] == "FileChangedOnDiskError"
            && result["diskAfterSameSize"] == "<html>same len!",
        "a same-size outside edit is caught by its mtime",
    );
    check(
        &mut results,
        result["loaded"] == "<html>same len!" && result["afterAccept"] == "written",
        "load-from-disk returns the disk text; writes resume after accept()",
    );
    check(
        &mut results,
        result["events"] == 2,
        "two outside edits, two events",
    );
    page.command("Page.close", json!({}))?;

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let total = results.len();
    if machine {
        println!(
            "{}",
            json!({"command":"test-disk-change-browser","passed":passed,"checks":total,"failures":total-passed})
        );
    }
    println!("\n{passed}/{total} checks passed");
    if passed != total {
        return Err(invalid(format!("{} checks failed", total - passed)));
    }
    Ok(())
}
