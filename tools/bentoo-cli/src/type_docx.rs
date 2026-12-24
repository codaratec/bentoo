// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of bento/type's real file-chooser DOCX import browser rig.
//! An independent WordprocessingML package is built in Rust (pinned fixture
//! oracle) and fed to the packaged editor through Chrome's real file chooser.
use crate::browser::{Browser, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::Write,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scripts/test-type-docx-browser.mjs";
const PIN: &str = "0d09b89a899b39a7c4a2c551c865d24c1e240e45955386b54688a3f101fb2785";
const FIXTURE_ORACLE: &str = "scripts/fixtures/type-docx.mjs";
const FIXTURE_ORACLE_PIN: &str = "56f50a5843711803c1e5f932326bc1311c527ca7a5a39a0bc0822e10e8add83d";
const ZIP_ORACLE: &str = "kernel/src/convert/zip.ts";
const ZIP_ORACLE_PIN: &str = "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9";
const SHELL: &str = "type/dist-single/Bento_Type.bento.html";
const PYTHON_DOCX: &str = "scripts/fixtures/type-docx-python.docx";
const PASSWORD: &str = "docx-🔒-秘密";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const DOC: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2ioAAAAASUVORK5CYII=";

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn pin(source: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    )
}
fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!("  {}    {}", if condition { "ok" } else { "FAIL" }, message);
    results.push((condition, message));
}
fn settle(page: &mut Page, millis: u64) -> io::Result<()> {
    page.evaluate(&format!("new Promise(r=>setTimeout(r,{millis}))"))?;
    Ok(())
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn paragraph(text: &str, properties: &str) -> String {
    format!(
        "<w:p>{}<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
        if properties.is_empty() {
            String::new()
        } else {
            format!("<w:pPr>{properties}</w:pPr>")
        },
        escape(text)
    )
}
fn item(text: &str, level: u32) -> String {
    paragraph(
        text,
        &format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"42\"/></w:numPr>"),
    )
}
fn cell(lines: &[&str]) -> String {
    let body: String = lines.iter().map(|line| paragraph(line, "")).collect();
    format!("<w:tc><w:tcPr/>{body}</w:tc>")
}
fn drawing() -> String {
    "<w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">\
<wp:extent cx=\"1905000\" cy=\"952500\"/><wp:docPr id=\"1\" name=\"fixture\" descr=\"独立 PNG 😀\"/>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"1\" name=\"fixture.png\" descr=\"独立 PNG 😀\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"pixel\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1905000\" cy=\"952500\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        .to_string()
}
fn base_body() -> String {
    let mut out = paragraph("合同标题😀", "<w:pStyle w:val=\"Heading2\"/>");
    out.push_str("<w:p><w:r><w:t xml:space=\"preserve\">前😀 </w:t></w:r>");
    out.push_str("<w:r><w:rPr><w:b/><w:color w:val=\"123ABC\"/></w:rPr><w:t>Bold</w:t></w:r>");
    out.push_str("<w:r><w:t xml:space=\"preserve\"> </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>斜体</w:t></w:r>");
    out.push_str("<w:r><w:tab/><w:t>line</w:t><w:br/></w:r>");
    out.push_str("<w:hyperlink r:id=\"safeLink\"><w:r><w:t>safe link</w:t></w:r></w:hyperlink>");
    out.push_str(
        "<w:r><w:t xml:space=\"preserve\"> end</w:t><w:footnoteReference w:id=\"7\"/></w:r></w:p>",
    );
    out.push_str(&item("项目一", 0));
    out.push_str(&item("nested decimal", 1));
    out.push_str("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>");
    out.push_str("<w:tr><w:trPr><w:tblHeader/></w:trPr>");
    out.push_str(&cell(&["项目"]));
    out.push_str(&cell(&["金额"]));
    out.push_str("</w:tr><w:tr>");
    out.push_str(&cell(&["服务", "维护"]));
    out.push_str(&cell(&["100.00"]));
    out.push_str("</w:tr></w:tbl>");
    out.push_str("<w:p><w:r><w:t>before image</w:t></w:r>");
    out.push_str(&drawing());
    out.push_str("<w:r><w:t>after image</w:t></w:r></w:p>");
    out
}
fn make_docx(body: &str) -> io::Result<Vec<u8>> {
    let main = "word/document.xml";
    let dir = "word/";
    let doc = format!(
        "<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1080\" w:right=\"1800\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr></w:body></w:document>"
    );
    let styles = format!(
        "<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:sz w:val=\"24\"/></w:rPr></w:rPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:outlineLvl w:val=\"1\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr></w:style></w:styles>"
    );
    let numbering = format!(
        "<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"7\">\
<w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"•\"/></w:lvl>\
<w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%2.\"/></w:lvl>\
</w:abstractNum><w:num w:numId=\"42\"><w:abstractNumId w:val=\"7\"/></w:num></w:numbering>"
    );
    let notes = format!(
        "<w:footnotes xmlns:w=\"{W}\"><w:footnote w:type=\"separator\" w:id=\"-1\">{}</w:footnote>\
<w:footnote w:type=\"continuationSeparator\" w:id=\"0\">{}</w:footnote>\
<w:footnote w:id=\"7\"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t>注释😀</w:t></w:r></w:p>{}</w:footnote></w:footnotes>",
        paragraph("separator ignored", ""),
        paragraph("continuation ignored", ""),
        paragraph("第二行", "")
    );
    let entries: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".into(),
            format!(
                "<Types xmlns=\"{CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/{main}\" ContentType=\"{DOC}\"/>\
<Override PartName=\"/{dir}styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/{dir}numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>\
<Override PartName=\"/{dir}footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
            )
            .into_bytes(),
        ),
        (
            "_rels/.rels".into(),
            format!(
                "<Relationships xmlns=\"{PKG}\"><Relationship Id=\"main\" Type=\"{R}/officeDocument\" Target=\"/{main}\"/><Relationship Id=\"core\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"
            )
            .into_bytes(),
        ),
        (main.into(), doc.into_bytes()),
        (
            "word/_rels/document.xml.rels".into(),
            format!(
                "<Relationships xmlns=\"{PKG}\">\
<Relationship Id=\"styles\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"numbers\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/><Relationship Id=\"notes\" Type=\"{R}/footnotes\" Target=\"footnotes.xml\"/>\
<Relationship Id=\"pixel\" Type=\"{R}/image\" Target=\"media/pixel.png\"/>\
<Relationship Id=\"safeLink\" Type=\"{R}/hyperlink\" Target=\"https://example.invalid/a?x=1&amp;y=2\" TargetMode=\"External\"/>\
<Relationship Id=\"unsafeLink\" Type=\"{R}/hyperlink\" Target=\"javascript:alert(1)\" TargetMode=\"External\"/>\
<Relationship Id=\"externalImage\" Type=\"{R}/image\" Target=\"https://network.invalid/tracker.png\" TargetMode=\"External\"/>\
<Relationship Id=\"chunk\" Type=\"{R}/aFChunk\" Target=\"https://network.invalid/chunk.html\" TargetMode=\"External\"/>\
</Relationships>"
            )
            .into_bytes(),
        ),
        ("word/styles.xml".into(), styles.into_bytes()),
        ("word/numbering.xml".into(), numbering.into_bytes()),
        ("word/footnotes.xml".into(), notes.into_bytes()),
        ("word/media/pixel.png".into(), STANDARD.decode(PNG_BASE64).map_err(invalid)?),
        (
            "docProps/core.xml".into(),
            "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>合同 &amp; résumé 😀</dc:title><dc:creator>Fixture 作者</dc:creator></cp:coreProperties>"
                .into(),
        ),
    ];
    let mut cursor = io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        for (name, data) in entries {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .large_file(false);
            zip.start_file(name, options)?;
            zip.write_all(&data)?;
        }
        zip.finish()?;
    }
    Ok(cursor.into_inner())
}
fn declared_size(bytes: &[u8], size: u32) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    let mut at = 0;
    while at + 46 <= copy.len() {
        if u32::from_le_bytes(copy[at..at + 4].try_into().unwrap()) == 0x02014b50 {
            let name_len = u16::from_le_bytes(copy[at + 28..at + 30].try_into().unwrap()) as usize;
            let name = String::from_utf8_lossy(&copy[at + 46..at + 46 + name_len]);
            if name.ends_with("document.xml") {
                copy[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
                return copy;
            }
        }
        at += 1;
    }
    copy
}

fn approve(root: &Path) -> io::Result<String> {
    for (relative, want) in [
        (SOURCE, PIN),
        (FIXTURE_ORACLE, FIXTURE_ORACLE_PIN),
        (ZIP_ORACLE, ZIP_ORACLE_PIN),
    ] {
        let source = fs::read_to_string(root.join(relative))?;
        if pin(&source) != want {
            return Err(invalid(format!(
                "{relative} changed; review its body before updating the pin"
            )));
        }
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("type packaged shell is missing; build it with bentoo build --app type first")
    })?;
    Ok(reqwest::Url::from_file_path(&shell)
        .map_err(|_| invalid("invalid packaged shell path"))?
        .to_string())
}

fn center(page: &mut Page, expression: &str) -> io::Result<Option<(f64, f64)>> {
    let value = page.evaluate(&format!(
        "(()=>{{const e={expression};if(!e)return null;e.scrollIntoView({{block:'center',inline:'center'}});const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()"
    ))?;
    Ok(value
        .as_array()
        .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))))
}
fn click_xy(page: &mut Page, x: f64, y: f64) -> io::Result<()> {
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        page.command(
            "Input.dispatchMouseEvent",
            json!({
                "type":kind,"x":x,"y":y,"modifiers":0,
                "button":if kind == "mouseMoved" { "none" } else { "left" },
                "buttons":buttons,"clickCount":1,"pointerType":"mouse"
            }),
        )?;
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}
fn click_selector(page: &mut Page, selector: &str) -> io::Result<bool> {
    let Some((x, y)) = center(
        page,
        &format!("document.querySelector({})", json!(selector)),
    )?
    else {
        return Ok(false);
    };
    click_xy(page, x, y)?;
    Ok(true)
}
fn click_button(page: &mut Page, label: &str) -> io::Result<bool> {
    let expression = format!(
        "[...document.querySelectorAll('button')].find(n=>n.textContent.trim()==={} || n.getAttribute('aria-label')==={})",
        json!(label),
        json!(label)
    );
    let Some((x, y)) = center(page, &expression)? else {
        return Ok(false);
    };
    click_xy(page, x, y)?;
    Ok(true)
}
fn assert_click_button(page: &mut Page, label: &str) -> io::Result<()> {
    if !click_button(page, label)? {
        return Err(invalid(format!("button {label:?} not found or has no box")));
    }
    Ok(())
}
fn click_point(page: &mut Page, fx: f64) -> io::Result<()> {
    let point = page.evaluate(&format!(
        "(()=>{{const e=document.querySelector('#paper p[data-kind=para]'),r=e.getBoundingClientRect();return [r.x+{fx},r.y+r.height/2]}})()"
    ))?;
    let x = point[0].as_f64().unwrap_or(0.0);
    let y = point[1].as_f64().unwrap_or(0.0);
    click_xy(page, x, y)?;
    Ok(())
}
fn key(page: &mut Page, name: &str, code: &str, vk: u32, modifiers: u32) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({
                "type":kind,"key":name,"code":code,
                "windowsVirtualKeyCode":vk,"nativeVirtualKeyCode":vk,
                "modifiers":if kind == "keyUp" { 0 } else { modifiers }
            }),
        )?;
    }
    Ok(())
}
fn type_text(page: &mut Page, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        page.command("Input.insertText", json!({"text":ch.to_string()}))?;
    }
    thread::sleep(Duration::from_millis(80));
    Ok(())
}
fn fill_label(page: &mut Page, label: &str, value: &str) -> io::Result<bool> {
    let found = page.evaluate(&format!(
        r#"(()=>{{const e=[...document.querySelectorAll('input,textarea')].find(n=>n.getAttribute('aria-label')==={} || document.querySelector('label[for="'+n.id+'"]')?.textContent.trim()==={} || n.closest('label')?.textContent.trim()==={});
          if(!e)return false;e.focus();return true}})()"#,
        json!(label),
        json!(label),
        json!(label)
    ))? == true;
    if found {
        type_text(page, value)?;
    }
    Ok(found)
}
fn wait_dialog(page: &mut Page, title: &str) -> io::Result<()> {
    page.wait(&format!(
        "[...document.querySelectorAll('[role=dialog]')].some(d=>(d.getAttribute('aria-label')||d.textContent).includes({}))",
        json!(title)
    ))
}
fn about(page: &mut Page) -> io::Result<()> {
    click_selector(page, "#mark")?;
    wait_dialog(page, "About this document")?;
    settle(page, 250)
}
fn choose(page: &mut Page, path: &Path) -> io::Result<()> {
    about(page)?;
    assert_click_button(page, "Import Word (.docx)…")?;
    let until = Instant::now() + Duration::from_secs(10);
    while !page.take_file_chooser_event() {
        if Instant::now() >= until {
            return Err(invalid(format!(
                "docx import file chooser did not open (buttons: {}, dialogs: {})",
                page.evaluate("[...document.querySelectorAll('button')].map(n=>n.textContent.trim()+'|'+n.disabled).join(' ; ')")?,
                page.evaluate("[...document.querySelectorAll('[role=dialog]')].map(n=>n.getAttribute('aria-label')||n.className).join(' ; ')")?
            )));
        }
        page.evaluate("new Promise(r=>setTimeout(r,20))")?;
    }
    let node = page
        .take_file_chooser()
        .ok_or_else(|| invalid("file chooser opened without a backend node"))?;
    page.command(
        "DOM.setFileInputFiles",
        json!({"backendNodeId":node,"files":[path.to_string_lossy()]}),
    )?;
    wait_dialog(page, "Import Word document")
}
fn ready(page: &mut Page) -> io::Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    while page.evaluate("[...document.querySelectorAll('button')].some(n=>n.textContent.trim()==='Import document')")?.as_bool() != Some(true) {
        if Instant::now() >= until {
            return Err(invalid(format!(
                "docx review did not produce Import document (dialog: {})",
                page.evaluate("[...document.querySelectorAll('[role=dialog]')].map(n=>n.textContent).join(' | ')")?
            )));
        }
        page.evaluate("new Promise(r=>setTimeout(r,50))")?;
    }
    Ok(())
}
fn unlock(page: &mut Page) -> io::Result<()> {
    if !fill_label(page, "Password", PASSWORD)? {
        return Err(invalid("password field not found"));
    }
    assert_click_button(page, "Unlock")?;
    page.wait("!!window.bento?.doc")
}
fn protect(page: &mut Page) -> io::Result<()> {
    about(page)?;
    assert_click_button(page, "Protect with a password…")?;
    if !fill_label(page, "New password", PASSWORD)?
        || !fill_label(page, "Repeat the password", PASSWORD)?
    {
        return Err(invalid("password protection fields not found"));
    }
    assert_click_button(page, "Set password")?;
    settle(page, 100)
}

struct Session {
    page: Page,
    errors: Vec<String>,
    requests: Vec<String>,
}
impl Session {
    fn open(browser: &Browser, url: &str, scratch: &Path) -> io::Result<Self> {
        let mut page = browser.page()?;
        page.set_mock_routes(vec![])?;
        page.command("Page.enable", json!({}))?;
        page.command("Runtime.enable", json!({}))?;
        page.command("Network.enable", json!({}))?;
        page.command(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source":"window.docxWrites=[];window.showSaveFilePicker=async()=>({name:'saved.bento.html',async createWritable(){return {async write(blob){window.docxWrites.push(await blob.text())},async close(){}}}});"}),
        )?;
        page.command(
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )?;
        page.set_accept_dialogs(true);
        page.command("Page.navigate", json!({"url":url}))?;
        page.wait("!!window.bento?.doc || !!window.bento?.locked")?;
        let _ = scratch;
        Ok(Self {
            page,
            errors: vec![],
            requests: vec![],
        })
    }
    fn drain(&mut self) {
        for event in self.page.take_events() {
            if event["method"] == "Runtime.exceptionThrown" {
                self.errors.push(event["params"].to_string());
            }
            if event["method"] == "Fetch.requestPaused" {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    if url.starts_with("http://") || url.starts_with("https://") {
                        self.requests.push(url.to_string());
                    }
                }
            }
        }
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-type-docx-browser"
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
    let bytes = make_docx(&base_body())?;
    let scratch = std::env::temp_dir().join(format!(
        "bentoo-docx-browser-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos()
    ));
    fs::create_dir(&scratch)?;
    let input = scratch.join("independent.docx");
    fs::write(&input, &bytes)?;

    let browser = Browser::launch()?;
    let body_re =
        regex::Regex::new(r#"(?is)<script\b[^>]*id="bento-doc"[^>]*>([\s\S]*?)</script>"#)
            .map_err(invalid)?;
    let mut results = vec![];

    for encrypted in [false, true] {
        let label = if encrypted { "encrypted" } else { "plain" };
        let mut state = Session::open(&browser, &shell_url, &scratch)?;
        let p = &mut state.page;
        p.evaluate(
            "window.bento.store.commit(d=>{d.title='Source document before import';d.collab={v:2,on:false,room:'offline-identity',key:'preserved-key',role:'writer'};d.revisions.push({id:'prior-version',at:'2026-12-01T00:00:00Z',label:'Prior',body:[{id:'old',kind:'para',text:'Previous private draft'}]})})",
        )?;
        if encrypted {
            protect(p)?;
        }
        let before = p.evaluate(
            "({doc:JSON.stringify(window.bento.doc),id:window.bento.doc.docId,depth:window.bento.store.undoDepth})",
        )?;
        choose(p, &input)?;
        ready(p)?;
        check(
            &mut results,
            p.evaluate(&format!(
                "JSON.stringify(window.bento.doc)==={}",
                json!(before["doc"])
            ))? == true,
            format!("{label}: parsing and findings do not mutate the current document"),
        );
        check(
            &mut results,
            p.evaluate("document.body.textContent.includes('Some Word features were simplified or skipped. Review the imported document before saving.')")? == true,
            format!("{label}: review reports image-flow approximations before applying"),
        );
        assert_click_button(p, "Import document")?;
        settle(p, 150)?;
        let imported = p.evaluate(
            "({doc:window.bento.doc,depth:window.bento.store.undoDepth,backend:window.bentoo.runtime})",
        )?;
        check(
            &mut results,
            imported["doc"]["docId"] == before["id"]
                && imported["doc"]["collab"]["key"] == "preserved-key"
                && imported["doc"]["revisions"][0]["id"] == "prior-version",
            format!("{label}: import retains live document identity, sharing and prior history"),
        );
        check(
            &mut results,
            imported["depth"].as_i64() == before["depth"].as_i64().map(|d| d + 1),
            format!("{label}: the entire import creates exactly one undo step"),
        );
        check(
            &mut results,
            imported["doc"]["title"] == "合同 & résumé 😀"
                && doc_body_has(&imported["doc"], "h2", "合同标题😀"),
            format!("{label}: imported title and semantic heading reach the real model"),
        );
        check(
            &mut results,
            doc_body_kind_count(&imported["doc"], "cell") == 4
                && doc_has_footnote(&imported["doc"], "注释😀\n第二行"),
            format!("{label}: table cells and multiline footnote text reach the editor"),
        );
        check(
            &mut results,
            p.evaluate("document.querySelectorAll('#paper table').length>0 && document.querySelectorAll('#paper img[src^=\"data:image/png\"]').length>0")?
                == true,
            format!("{label}: table and embedded picture render offline"),
        );
        check(
            &mut results,
            p.evaluate("(()=>{const n=document.querySelector('#paper .t-font[data-color=\"#123ABC\"]');return !!n && getComputedStyle(n).color==='rgb(18, 58, 188)' && n.textContent==='Bold'})()")? == true,
            format!("{label}: imported inline color actually renders on the correct UTF-16 text range"),
        );
        check(
            &mut results,
            imported["backend"]["app"] == "type" && imported["backend"]["backend"] == "rust-wasm",
            format!("{label}: DOCX import retains the isolated type WASM backend"),
        );
        if !click_selector(p, "#undo")? {
            return Err(invalid("#undo not found"));
        }
        check(
            &mut results,
            p.evaluate(&format!(
                "JSON.stringify(window.bento.doc)==={}",
                json!(before["doc"])
            ))? == true,
            format!("{label}: one Undo restores the exact original document"),
        );
        if !click_selector(p, "#redo")? {
            return Err(invalid("#redo not found"));
        }
        check(
            &mut results,
            p.evaluate("window.bento.doc.body.some(b=>b.text==='before image')")? == true,
            format!("{label}: Redo restores the imported body"),
        );
        click_point(p, 4.0)?;
        key(p, "End", "End", 35, 0)?;
        type_text(p, "!")?;
        check(
            &mut results,
            p.evaluate("window.bento.doc.body.some(b=>b.marks?.some(m=>m.color==='#123ABC' && b.text.slice(m.from,m.to)==='Bold'))")? == true,
            format!("{label}: normal editing does not strip the imported run color"),
        );
        assert_click_button(p, "Save")?;
        p.wait("window.docxWrites.length===1")?;
        let html = p
            .evaluate("window.docxWrites[0]")?
            .as_str()
            .unwrap_or("")
            .to_string();
        let saved_body: Value = serde_json::from_str(
            body_re
                .captures(&html)
                .map(|c| c[1].to_string())
                .ok_or_else(|| invalid("saved file has no #bento-doc block"))?
                .as_str(),
        )
        .map_err(invalid)?;
        check(
            &mut results,
            saved_body["format"] == if encrypted { "bento/enc" } else { "bento/type" },
            format!("{label}: the imported file uses the existing plain/encrypted save format"),
        );
        if encrypted {
            check(
                &mut results,
                !html.contains("合同标题😀")
                    && !html.contains("Previous private draft")
                    && !html.contains("data-bento-preview"),
                format!("{label}: protected import saves no plaintext text/history/preview"),
            );
        }
        let saved = scratch.join(if encrypted {
            "protected.bento.html"
        } else {
            "plain.bento.html"
        });
        fs::write(&saved, &html)?;
        let saved_url = reqwest::Url::from_file_path(&saved)
            .map_err(|_| invalid("invalid saved file path"))?
            .to_string();
        let mut reopened = Session::open(&browser, &saved_url, &scratch)?;
        if encrypted {
            check(
                &mut results,
                reopened.page.evaluate("document.title")? == "bentoo/type",
                format!("{label}: protected imported file reopens at a neutral password gate"),
            );
            unlock(&mut reopened.page)?;
        }
        check(
            &mut results,
            reopened.page.evaluate(&format!(
                "window.bento.doc.docId==={} && window.bento.doc.body.some(b=>b.kind==='image') && window.bento.doc.body.some(b=>b.marks?.some(m=>m.color==='#123ABC'))",
                json!(before["id"])
            ))? == true,
            format!("{label}: saved file reopens with original identity, embedded image and text color"),
        );
        state.drain();
        reopened.drain();
        check(
            &mut results,
            state.errors.is_empty() && reopened.errors.is_empty(),
            format!("{label}: import, undo, edit, save and reopen produce no page errors"),
        );
        check(
            &mut results,
            !state
                .requests
                .iter()
                .any(|url| url.contains("network.invalid") || url.contains("example.invalid")),
            format!("{label}: DOCX relationships and pictures never trigger a network request"),
        );
    }

    let mut state = Session::open(&browser, &shell_url, &scratch)?;
    let p = &mut state.page;
    let malformed = vec![1u8, 2, 3];
    let mut encrypted_header = vec![0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0, 0];
    encrypted_header.extend_from_slice(&bytes[encrypted_header.len()..]);
    for (name, data, text) in [
        ("malformed", malformed, "This Word file could not be read."),
        ("encrypted", encrypted_header, "This Word file is encrypted"),
        (
            "oversize",
            declared_size(&bytes, 9 * 1024 * 1024),
            "This Word file exceeds the import limits",
        ),
        (
            "unsupported",
            make_docx("<w:altChunk r:id=\"chunk\"/>")?,
            "This Word file contains only unsupported content",
        ),
    ] {
        let path = scratch.join(format!("{name}.docx"));
        fs::write(&path, data)?;
        let before = p.evaluate(
            "JSON.stringify({doc:window.bento.doc,depth:window.bento.store.undoDepth})",
        )?;
        choose(p, &path)?;
        p.wait(&format!(
            "[...document.querySelectorAll('[role=alert]')].some(n=>n.textContent.includes({}))",
            json!(text)
        ))?;
        check(
            &mut results,
            p.evaluate(&format!(
                "JSON.stringify({{doc:window.bento.doc,depth:window.bento.store.undoDepth}})==={}",
                json!(before)
            ))? == true,
            format!("{name} input leaves document and undo history untouched"),
        );
        assert_click_button(p, "Close")?;
        settle(p, 100)?;
    }
    choose(p, &input)?;
    ready(p)?;
    assert_click_button(p, "Cancel")?;
    check(
        &mut results,
        p.evaluate("!window.bento.doc.body.some(b=>b.text==='before image')")? == true,
        "cancelling the review imports nothing",
    );
    choose(p, &input)?;
    ready(p)?;
    p.evaluate("window.bento.store.commit(d=>{d.title='Changed while reviewing'})")?;
    assert_click_button(p, "Import document")?;
    settle(p, 100)?;
    check(
        &mut results,
        p.evaluate("[...document.querySelectorAll('[role=alert]')].some(n=>n.textContent.includes('The open document changed during import.'))")? == true
            && p.evaluate("window.bento.doc.title")? == "Changed while reviewing",
        "a concurrent document change cannot be overwritten by a stale import",
    );
    assert_click_button(p, "Cancel")?;
    settle(p, 100)?;

    let python = root.join(PYTHON_DOCX);
    choose(p, &python)?;
    ready(p)?;
    assert_click_button(p, "Import document")?;
    settle(p, 150)?;
    check(
        &mut results,
        p.evaluate("window.bento.doc.title==='python-docx independent source' && window.bento.doc.body.some(b=>b.kind==='h1') && window.bento.doc.body.some(b=>b.kind==='image')")? == true,
        "an independently produced compressed python-docx file imports in the real browser",
    );
    let blank = scratch.join("blank.docx");
    fs::write(&blank, make_docx(&paragraph("", ""))?)?;
    choose(p, &blank)?;
    ready(p)?;
    assert_click_button(p, "Import document")?;
    settle(p, 150)?;
    check(
        &mut results,
        p.evaluate("window.bento.doc.body.length===1 && window.bento.doc.body[0].text===''")?
            == true,
        "a legitimate blank DOCX can be deliberately imported",
    );
    if !click_selector(p, "#undo")? {
        return Err(invalid("#undo not found"));
    }
    check(
        &mut results,
        p.evaluate("window.bento.doc.title")? == "python-docx independent source",
        "blank import remains undoable",
    );
    p.evaluate("window.bento.store.doc.readonly=true")?;
    about(p)?;
    check(
        &mut results,
        p.evaluate("[...document.querySelectorAll('button')].find(n=>n.textContent.trim()==='Import Word (.docx)…')?.disabled")? == true,
        "read-only documents cannot open the importer",
    );
    assert_click_button(p, "Close")?;
    settle(p, 100)?;
    p.evaluate("window.bento.store.doc.readonly=false;window.bento.store.commit(d=>{d.collab={role:'reader',room:'offline',key:'read-key',on:false,v:2}},{system:true})")?;
    about(p)?;
    check(
        &mut results,
        p.evaluate("[...document.querySelectorAll('button')].find(n=>n.textContent.trim()==='Import Word (.docx)…')?.disabled")? == true,
        "receive-only capabilities cannot open the importer",
    );
    state.drain();
    check(
        &mut results,
        state.errors.is_empty(),
        "invalid, cancelled and capability-gated imports produce no page errors",
    );

    let _ = fs::remove_dir_all(&scratch);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!(
        "\n{passed}/{} offline type DOCX browser checks passed",
        results.len()
    );
    if machine {
        println!(
            "{}",
            json!({"command":"test-type-docx-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("type DOCX browser checks failed"));
    }
    Ok(())
}

fn doc_body_has(doc: &Value, kind: &str, text: &str) -> bool {
    doc["body"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|b| b["kind"] == kind && b["text"] == text))
}
fn doc_body_kind_count(doc: &Value, kind: &str) -> usize {
    doc["body"]
        .as_array()
        .map(|rows| rows.iter().filter(|b| b["kind"] == kind).count())
        .unwrap_or(0)
}
fn doc_has_footnote(doc: &Value, needle: &str) -> bool {
    doc["footnotes"]
        .as_object()
        .is_some_and(|notes| notes.values().any(|value| value.as_str() == Some(needle)))
}
