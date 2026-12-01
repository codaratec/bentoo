// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Office regressions against real packaged editors and independent ZIP producers.
use super::{invalid, Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Cursor, Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn assert(value: bool, message: &str) -> io::Result<()> {
    if value {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn click(page: &mut Page, expression: &str) -> io::Result<()> {
    let hidden_menu=page.evaluate(&format!("(()=>{{const e={expression};if(!e)throw Error('Missing control');return !e.getBoundingClientRect().width && !!e.closest('.dx-dd')?.querySelector('.dx-dd-trig')}})()"))?==true;
    if hidden_menu {
        click(
            page,
            &format!("({expression}).closest('.dx-dd').querySelector('.dx-dd-trig')"),
        )?;
    }
    let point=page.evaluate(&format!("(()=>{{const e={expression};if(!e)throw Error('Missing control');e.scrollIntoView({{block:'center'}});const r=e.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}}}})()"))?;
    for kind in ["mousePressed", "mouseReleased"] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":point["x"],"y":point["y"],"button":"left","clickCount":1}),
        )?;
    }
    Ok(())
}
fn button(page: &mut Page, text: &str) -> io::Result<()> {
    click(
        page,
        &format!(
            "[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==={})",
            serde_json::to_string(text)?
        ),
    )
}
fn choose(page: &mut Page, path: &Path, control: &str) -> io::Result<()> {
    page.command(
        "Page.setInterceptFileChooserDialog",
        json!({"enabled":true}),
    )?;
    page.file_chooser = None;
    click(page, control)?;
    let until = Instant::now() + Duration::from_secs(10);
    while page.file_chooser.is_none() {
        page.evaluate("true")?;
        if Instant::now() > until {
            return Err(invalid("native file chooser interception timed out"));
        }
        thread::sleep(Duration::from_millis(20));
    }
    let node = page.file_chooser.take().unwrap();
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":node,"files":[path]}),
    )?;
    Ok(())
}
fn parts(bytes: &[u8]) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
    if zip.len() > 4096 {
        return Err(invalid("Office fixture ZIP entry budget"));
    }
    let mut result = BTreeMap::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(invalid)?;
        if file.is_dir() {
            continue;
        }
        total += file.size();
        if file.size() > 32 * 1024 * 1024 || total > 64 * 1024 * 1024 {
            return Err(invalid("Office fixture ZIP expansion budget"));
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        if result.insert(file.name().to_string(), data).is_some() {
            return Err(invalid("duplicate Office fixture ZIP part"));
        }
    }
    Ok(result)
}
fn macro_fixture(source: &[u8]) -> io::Result<Vec<u8>> {
    let mut entries = parts(source)?;
    for (name,from,to) in [
        ("[Content_Types].xml","application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml","application/vnd.ms-excel.sheet.macroEnabled.main+xml"),
        ("[Content_Types].xml","</Types>","<Override PartName=\"/xl/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>"),
        ("xl/_rels/workbook.xml.rels","</Relationships>","<Relationship Id=\"rNativeVBA\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>"),
    ] {
        let text=String::from_utf8(entries[name].clone()).map_err(invalid)?;
        assert(text.contains(from),"independent macro fixture overlay did not match")?;
        entries.insert(name.into(),text.replace(from,to).into_bytes());
    }
    // Opaque sentinel bytes test retention; they are not an executable VBA program.
    entries.insert(
        "xl/vbaProject.bin".into(),
        vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 7, 8, 9, 10],
    );
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(invalid)?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish().map_err(invalid)?.into_inner())
}
fn export_excel(page: &mut Page) -> io::Result<(Vec<u8>, Value)> {
    page.evaluate("window.__nativeExcel=null;window.__nativeExcelName=null")?;
    click(page, "document.querySelector('[data-act=\"export-xlsx\"]')")?;
    page.wait("!!window.__nativeExcel")?;
    let exported = page.evaluate("({blob:window.__nativeExcel,name:window.__nativeExcelName})")?;
    let bytes = STANDARD
        .decode(
            exported["blob"]["base64"]
                .as_str()
                .ok_or_else(|| invalid("Excel export has no bytes"))?,
        )
        .map_err(invalid)?;
    Ok((bytes, exported))
}
pub fn excel(root: &Path, page: &mut Page) -> io::Result<()> {
    page.evaluate("(()=>{const create=URL.createObjectURL;URL.createObjectURL=function(blob){if(/spreadsheet|excel/i.test(blob.type))blob.arrayBuffer().then(b=>{let s='';for(const x of new Uint8Array(b))s+=String.fromCharCode(x);window.__nativeExcel={type:blob.type,base64:btoa(s)}});return create.call(URL,blob)};const click=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){window.__nativeExcelName=this.download;return click.call(this)};const d=structuredClone(window.bento.doc);d.sheets=[{id:'native-before-excel',name:'Before Excel',kind:'canvas',cells:{}}];delete d.excelSources;d.assets={};if(!window.bento.loadDoc(JSON.stringify(d)))throw Error('Cannot load native workbook fixture');window.__nativeExcelIdentity=window.bento.doc.docId})()")?;
    let source = fs::read(root.join("scripts/fixtures/dash-excel-independent.xlsx"))?;
    let original = parts(&source)?;
    let keep: Vec<_> = original
        .keys()
        .filter(|n| {
            [
                "/charts/",
                "/drawings/",
                "/media/",
                "/tables/",
                "comments",
                ".vml",
            ]
            .iter()
            .any(|s| n.contains(s))
        })
        .cloned()
        .collect();
    assert(
        keep.len() >= 6,
        "independent Excel fixture lacks source objects",
    )?;
    choose(
        page,
        &root.join("scripts/fixtures/dash-excel-independent.xlsx"),
        "document.querySelector('[data-act=\"import-xlsx\"]')",
    )?;
    page.wait("Object.keys(window.bento.doc.excelSources??{}).length===1")?;
    assert(page.evaluate("window.bento.doc.docId===window.__nativeExcelIdentity && Object.keys(window.bento.doc.assets).length===2")?==true,"Excel import changed identity or lost source/baseline assets")?;
    click(
        page,
        "document.querySelector('.dg-row[data-row=\"0\"] .dg-cell[data-ci=\"1\"]')",
    )?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyDown","key":"7","code":"Digit7","text":"7","windowsVirtualKeyCode":55}),
    )?;
    page.command("Input.insertText", json!({"text":"77"}))?;
    page.command(
        "Input.dispatchKeyEvent",
        json!({"type":"keyDown","key":"Enter","code":"Enter","windowsVirtualKeyCode":13}),
    )?;
    let source_cell = regex::Regex::new(r#"<c\b[^>]*\br="B2"[^>]*>([\s\S]*?)</c>"#).unwrap();
    for stage in 0..2 {
        let (bytes, _) = export_excel(page)?;
        let exported = parts(&bytes)?;
        assert(
            keep.iter().all(|n| exported.get(n) == original.get(n)),
            "Excel source chart/image/comments/table/VML bytes changed",
        )?;
        let sheet =
            String::from_utf8(exported["xl/worksheets/sheet1.xml"].clone()).map_err(invalid)?;
        let cell = source_cell
            .captures(&sheet)
            .map(|c| c[1].to_string())
            .ok_or_else(|| invalid("exported Excel B2 is absent"))?;
        assert(
            cell.contains("<v>777</v>"),
            "real Excel UI edit did not reach original source B2",
        )?;
        if stage == 0 {
            assert(page.evaluate("(async()=>{const html=await window.bento.serialize();const d=new DOMParser().parseFromString(html,'text/html');return window.bento.loadDoc(d.getElementById('bento-doc').textContent)})()")?==true,"Excel serialization/reopen failed")?;
        }
    }
    let macro_bytes = macro_fixture(&source)?;
    let macro_path = root.join("tools/bentoo-cli/.cache/native-macro-fixture.xlsm");
    fs::write(&macro_path, &macro_bytes)?;
    let base64 = serde_json::to_string(&STANDARD.encode(&macro_bytes))?;
    page.evaluate("(()=>{const d=structuredClone(window.bento.doc);d.sheets=[{id:'native-before-macro',name:'Before macro',kind:'canvas',cells:{}}];delete d.excelSources;delete d.sync;d.assets={};return window.bento.loadDoc(JSON.stringify(d))})()")?;
    page.evaluate(&format!("(()=>{{const raw=atob({base64}),bytes=Uint8Array.from(raw,c=>c.charCodeAt(0)),t=new DataTransfer();t.items.add(new File([bytes],'Native.xlsm',{{type:'application/vnd.ms-excel.sheet.macroEnabled.12'}}));document.dispatchEvent(new DragEvent('dragover',{{bubbles:true,cancelable:true,dataTransfer:t}}));document.dispatchEvent(new DragEvent('drop',{{bubbles:true,cancelable:true,dataTransfer:t}}));}})()"))?;
    page.wait("Object.keys(window.bento.doc.excelSources??{}).length===1")?;
    let (bytes, metadata) = export_excel(page)?;
    assert(
        metadata["name"]
            .as_str()
            .is_some_and(|s| s.ends_with(".xlsm"))
            && metadata["blob"]["type"].as_str().is_some_and(|s| {
                s.eq_ignore_ascii_case("application/vnd.ms-excel.sheet.macroEnabled.12")
            }),
        "macro export lost XLSM filename/MIME",
    )?;
    assert(
        parts(&bytes)?.get("xl/vbaProject.bin") == parts(&macro_bytes)?.get("xl/vbaProject.bin"),
        "macro source opaque bytes were lost",
    )?;
    assert(
        page.exceptions.is_empty(),
        "native Excel browser regression raised page errors",
    )?;
    println!("bentoo/dash: native CDP actual chooser/edit/export, source chart/image/comments/VML/table bytes, save/reopen and opaque XLSM retention passed");
    Ok(())
}

pub fn word(root: &Path, page: &mut Page, browser: &Browser) -> io::Result<()> {
    let before=page.evaluate("({id:window.bento.doc.docId,doc:JSON.stringify(window.bento.doc),depth:window.bento.store.undoDepth})")?;
    click(page, "document.getElementById('mark')")?;
    let control="[...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Import Word (.docx)…')";
    choose(
        page,
        &root.join("scripts/fixtures/type-docx-python.docx"),
        control,
    )?;
    page.wait("[...document.querySelectorAll('button')].some(b=>b.textContent.trim()==='Import document')")?;
    assert(
        page.evaluate("JSON.stringify(window.bento.doc)")? == before["doc"],
        "Word review mutated live document before approval",
    )?;
    button(page, "Import document")?;
    page.wait("window.bento.doc.title==='python-docx independent source'")?;
    let imported=page.evaluate("({id:window.bento.doc.docId,depth:window.bento.store.undoDepth,heading:window.bento.doc.body.some(b=>b.kind==='h1'),image:window.bento.doc.body.some(b=>b.kind==='image'),table:!!document.querySelector('#paper table'),picture:!!document.querySelector('#paper img[src^=\"data:image/\"]')})")?;
    assert(
        imported["id"] == before["id"]
            && imported["depth"].as_u64() == before["depth"].as_u64().map(|n| n + 1)
            && ["heading", "image", "table", "picture"]
                .iter()
                .all(|k| imported[k] == true),
        "Word import lost identity, one-step undo or rendered content",
    )?;
    click(page, "document.getElementById('undo')")?;
    assert(
        page.evaluate("JSON.stringify(window.bento.doc)")? == before["doc"],
        "Word undo did not restore exact source document",
    )?;
    click(page, "document.getElementById('redo')")?;
    let html = page.evaluate("window.bento.serializeAuto()")?;
    let saved = root.join("tools/bentoo-cli/.cache/native-word-roundtrip.bento.html");
    fs::write(
        &saved,
        html.as_str()
            .ok_or_else(|| invalid("Word self-save has no HTML"))?,
    )?;
    let mut reopened = browser.page()?;
    reopened.command("Page.enable", json!({}))?;
    reopened.command("Runtime.enable", json!({}))?;
    reopened.command("Network.enable", json!({}))?;
    reopened.command(
        "Network.setBlockedURLs",
        json!({"urls":["http://*","https://*"]}),
    )?;
    let url =
        reqwest::Url::from_file_path(saved).map_err(|_| invalid("invalid Word saved path"))?;
    reopened.command("Page.navigate", json!({"url":url.as_str()}))?;
    reopened.wait("!!window.bento?.doc")?;
    assert(reopened.evaluate("window.bento.doc.docId")?==before["id"] && reopened.evaluate("window.bento.doc.title==='python-docx independent source' && window.bento.doc.body.some(b=>b.kind==='image')")?==true && reopened.exceptions.is_empty() && page.exceptions.is_empty(),"Word saved document did not reopen independently")?;
    reopened.command("Page.close", json!({}))?;
    println!("bentoo/type: native CDP actual DOCX chooser/review/import, rendered headings/table/picture, exact undo/redo, identity and standalone save/reopen passed");
    Ok(())
}
