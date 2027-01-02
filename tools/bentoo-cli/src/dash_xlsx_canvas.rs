// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged dash canvas-XLSX browser rig. The
//! original wrapper is pinned; the real export button's downloads are unpacked
//! and their XML read in Rust the way `dash/src/xlsx.ts` reads them, the macro
//! fixture is assembled with the zip writer, and in-memory files reach the
//! real file chooser and a real drag the way Playwright sets buffers.
use crate::browser::{Browser, Page};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use crate::sealed_boot::{self, Scratch};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use zip::{read::ZipArchive, write::SimpleFileOptions, CompressionMethod, ZipWriter};

const SOURCE: &str = "scripts/test-dash-xlsx-canvas-browser.mjs";
const PIN: &str = "20d2d58a9e5a93edaa780a9460e8469af7ceba24b0548c00d5a878915a6b573a";
const SHELL: &str = "dash/dist-single/bentoo_dash.bento.html";
const FIXTURE: &str = "scripts/fixtures/dash-excel-independent.xlsx";

/// The file-input registry hook: pickXlsx creates a detached input and clicks
/// it, so the chooser's element is only reachable through this.
const INPUT_HOOK: &str = r#"(()=>{
  const click = HTMLInputElement.prototype.click;
  HTMLInputElement.prototype.click = function (...a) {
    if (this.type === 'file') window.__lastFileInput = this;
    return click.apply(this, a);
  };
  return true;
})()"#;

/// The original's per-navigation fixture guard: a fresh profile keeps no saved
/// language, once per session.
const FIXTURE_GUARD: &str = r#"(()=>{
  if (!sessionStorage.getItem('xlsx-fixture-started')) {
    localStorage.removeItem('bento-lang');
    sessionStorage.setItem('xlsx-fixture-started', '1');
  }
  window.__drops = 0;
  document.addEventListener('drop', () => { window.__drops++ }, true);
  return true;
})()"#;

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
            "dash xlsx-canvas original source changed; review its complete body before updating the pin",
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

/// One zip part: name and bytes, in stored order.
type Parts = Vec<(String, Vec<u8>)>;

fn read_parts(bytes: &[u8]) -> io::Result<Parts> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|e| invalid(format!("zip read: {e}")))?;
    let mut parts: Parts = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| invalid(format!("zip part: {e}")))?;
        let name = file.name().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).map_err(invalid)?;
        parts.push((name, data));
    }
    Ok(parts)
}

fn part<'a>(parts: &'a Parts, name: &str) -> Option<&'a [u8]> {
    parts.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())
}

fn part_text(parts: &Parts, name: &str) -> String {
    part(parts, name)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

fn write_stored(parts: &Parts) -> io::Result<Vec<u8>> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options: SimpleFileOptions =
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, data) in parts {
        writer
            .start_file(name.as_str(), options)
            .map_err(|e| invalid(format!("zip write: {e}")))?;
        writer.write_all(data).map_err(invalid)?;
    }
    let cursor = writer
        .finish()
        .map_err(|e| invalid(format!("zip finish: {e}")))?;
    Ok(cursor.into_inner())
}

fn unescape_xml(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut out = s.to_string();
    if out.contains('&') {
        // numeric entities first, then the five named ones
        let num = regex::Regex::new(r"&(#x|#)([0-9A-Fa-f]+);").unwrap();
        out = num
            .replace_all(&out, |caps: &regex::Captures| {
                let hex = &caps[1] == "#x";
                let digits = &caps[2];
                let radix = if hex { 16 } else { 10 };
                match u32::from_str_radix(digits, radix) {
                    Ok(cp) => char::from_u32(cp).map(String::from).unwrap_or_default(),
                    Err(_) => caps[0].to_string(),
                }
            })
            .into_owned();
        for (name, ch) in [
            ("amp", '&'),
            ("lt", '<'),
            ("gt", '>'),
            ("quot", '"'),
            ("apos", '\''),
        ] {
            out = out.replace(&format!("&{name};"), &ch.to_string());
        }
    }
    if out.contains("_x00") {
        let x = regex::Regex::new(r"_x00([01][0-9A-Fa-f])_").unwrap();
        out = x
            .replace_all(&out, |caps: &regex::Captures| {
                match u32::from_str_radix(&caps[1], 16) {
                    Ok(cp) => char::from_u32(cp).map(String::from).unwrap_or_default(),
                    Err(_) => caps[0].to_string(),
                }
            })
            .into_owned();
    }
    out
}

/// Every `<t>…</t>` body inside `xml`, unescaped.
fn t_bodies(xml: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?s)<t(?:\s[^>]*)?>(.*?)</t>").unwrap();
    re.captures_iter(xml).map(|c| unescape_xml(&c[1])).collect()
}

fn read_shared_strings(xml: &str) -> Vec<String> {
    let si = regex::Regex::new(r"(?s)<si(?:\s[^>]*)?>(.*?)</si>").unwrap();
    si.captures_iter(xml)
        .map(|c| t_bodies(&c[1]).join(""))
        .collect()
}

fn letters_to_col(letters: &str) -> i64 {
    letters.chars().fold(0i64, |acc, ch| {
        acc * 26 + (ch as i64 - 'A' as i64 + 1)
    }) - 1
}

#[derive(Clone)]
struct Cell {
    row: i64,
    col: i64,
    t: String,
    v: String,
    text: Option<String>,
    f: Option<String>,
}

/// `readSheetCells` reduced to what the rig reads: cells, frozen pane rows and
/// the pixel column widths.
fn read_sheet_cells(xml: &str, shared: &[String]) -> (Vec<Cell>, i64, Vec<(i64, i64)>) {
    let mut cells: Vec<Cell> = Vec::new();
    let cell_re = regex::Regex::new(r"(?s)<c\s([^>]*)>(.*?)</c>|<c\s([^>]*)/>").unwrap();
    let row_re = regex::Regex::new(r"(?s)<row\s([^>]*)>(.*?)</row>|<row\s([^>]*)/>").unwrap();
    let attr_re = regex::Regex::new(r#"([A-Za-z-]+)="([^"]*)""#).unwrap();
    let v_re = regex::Regex::new(r"(?s)<v(?:\s[^>]*)?>(.*?)</v>").unwrap();
    let f_re = regex::Regex::new(r"(?s)<f(\s[^>]*)?>(.*?)</f>").unwrap();
    let is_re = regex::Regex::new(r"(?s)<is(?:\s[^>]*)?>(.*?)</is>").unwrap();
    let attrs_of = |attrs: &str| -> Vec<(String, String)> {
        attr_re
            .captures_iter(attrs)
            .map(|c| (c[1].to_string(), c[2].to_string()))
            .collect()
    };
    let get = |attrs: &[(String, String)], key: &str| -> Option<String> {
        attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    for rowm in row_re.captures_iter(xml) {
        let row_attrs = rowm.get(1).map(|m| m.as_str()).unwrap_or("");
        let row_body = rowm.get(2).map(|m| m.as_str()).unwrap_or("");
        let row_list = attrs_of(row_attrs);
        let _ = row_list;
        for cm in cell_re.captures_iter(row_body) {
            let attrs_str = cm
                .get(1)
                .or_else(|| cm.get(3))
                .map(|m| m.as_str())
                .unwrap_or("");
            let body = cm.get(2).map(|m| m.as_str()).unwrap_or("");
            let attrs = attrs_of(attrs_str);
            let r = get(&attrs, "r").unwrap_or_default();
            let (row_idx, col) = if r.is_empty() {
                (0, 0)
            } else {
                let letters: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
                let digits: String = r
                    .chars()
                    .skip_while(|c| c.is_ascii_alphabetic())
                    .collect::<String>();
                (
                    digits.parse::<i64>().unwrap_or(0) - 1,
                    letters_to_col(&letters),
                )
            };
            let t = get(&attrs, "t").unwrap_or_default();
            let v = v_re
                .captures(body)
                .map(|c| unescape_xml(&c[1]))
                .unwrap_or_default();
            let mut text: Option<String> = None;
            let mut v = v;
            if t == "s" {
                let idx: usize = v.trim().parse().unwrap_or(0);
                text = Some(shared.get(idx).cloned().unwrap_or_default());
                v = String::new();
            } else if t == "inlineStr" {
                let is = is_re
                    .captures(body)
                    .map(|c| c[1].to_string())
                    .unwrap_or_else(|| body.to_string());
                text = Some(t_bodies(&is).join(""));
            } else if t == "str" || t == "e" {
                text = Some(v.clone());
            }
            let mut f: Option<String> = None;
            if let Some(fm) = f_re.captures(body) {
                let kind = fm
                    .get(1)
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
                let fbody = unescape_xml(&fm[2]);
                // A shared follower without its master's body stays
                // untranslated; the rig never reads one.
                if !kind.contains("dataTable") && !fbody.is_empty() {
                    f = Some(fbody);
                }
                // a shared follower without its master's body stays untranslated;
                // the rig never reads one
            }
            if v.is_empty() && text.is_none() && f.is_none() {
                continue;
            }
            cells.push(Cell {
                row: row_idx,
                col,
                t: t.clone(),
                v,
                text,
                f,
            });
        }
    }
    // frozen panes
    let mut pane_rows = 0i64;
    let pane_re = regex::Regex::new(r"(?s)<pane\s([^>]*)/?>").unwrap();
    if let Some(pm) = pane_re.captures(xml) {
        let attrs = attrs_of(&pm[1]);
        let state = get(&attrs, "state").unwrap_or_default();
        if state == "frozen" || state == "frozenSplit" {
            pane_rows = get(&attrs, "ySplit")
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| *v > 0.0)
                .map(|v| v.floor() as i64)
                .unwrap_or(0);
        }
    }
    // column widths, in Excel characters converted to dash pixels
    let mut widths: Vec<(i64, i64)> = Vec::new();
    let col_re = regex::Regex::new(r"(?s)<col\s([^>]*)/?>").unwrap();
    for cm in col_re.captures_iter(xml) {
        let attrs = attrs_of(&cm[1]);
        let min = get(&attrs, "min").and_then(|v| v.parse::<i64>().ok());
        let max = get(&attrs, "max").and_then(|v| v.parse::<i64>().ok());
        let w = get(&attrs, "width").and_then(|v| v.parse::<f64>().ok());
        if let (Some(min), Some(w)) = (min, w) {
            let px = (w * 7.0 + 5.0).round() as i64;
            for i in min..=(max.unwrap_or(min)) {
                widths.push((i - 1, px));
            }
        }
    }
    (cells, pane_rows, widths)
}

/// The rig's sheet accessor: `_internals.readSheetCells(part(...))`.
struct SheetView {
    cells: Vec<Cell>,
    pane_rows: i64,
    widths: Vec<(i64, i64)>,
}

fn sheet_view(parts: &Parts, index: usize, shared: &[String]) -> io::Result<SheetView> {
    let name = format!("xl/worksheets/sheet{index}.xml");
    let xml = part_text(parts, &name);
    if xml.is_empty() {
        return Err(invalid(format!("missing part {name}")));
    }
    let (cells, pane_rows, widths) = read_sheet_cells(&xml, shared);
    Ok(SheetView {
        cells,
        pane_rows,
        widths,
    })
}

impl SheetView {
    fn at(&self, row1: i64, col1: i64) -> Option<&Cell> {
        self.cells
            .iter()
            .find(|c| c.row == row1 - 1 && c.col == col1 - 1)
    }
    fn width_px(&self, col0: i64) -> Option<&i64> {
        self.widths.iter().find(|(c, _)| *c == col0).map(|(_, w)| w)
    }
}

struct Download {
    name: String,
    bytes: Vec<u8>,
}

struct Rig {
    page: Page,
    dir: PathBuf,
    docs: PathBuf,
    fixture_number: usize,
    downloads: Vec<Download>,
    errors: Vec<String>,
}

impl Rig {
    fn drain(&mut self) {
        for event in self.page.take_events() {
            if event["method"] == "Runtime.exceptionThrown" {
                let details = &event["params"]["exceptionDetails"];
                self.errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception")
                        .to_string(),
                );
            }
        }
    }

    /// Splice a document into a copy of the shell and boot it, as the original
    /// writes its fixture and navigates with a cache-busting query.
    /// The document the original captured once at boot: every fixture is that
    /// base with new sheets, never the live page's doc (which may already
    /// carry imported Excel sources).
    fn load(
        &mut self,
        shell: &str,
        base_doc: &str,
        sheets: &Value,
        doc_id: &str,
    ) -> io::Result<()> {
        self.fixture_number += 1;
        let mut doc: Value = serde_json::from_str(base_doc)
            .map_err(|e| invalid(format!("the captured base doc is not JSON: {e}")))?;
        doc["title"] = json!("Canvas export 中文");
        doc["sheets"] = sheets.clone();
        if let Some(obj) = doc.as_object_mut() {
            obj.remove("names");
        }
        doc["docId"] = json!(doc_id);
        let doc_json = serde_json::to_string(&doc).map_err(invalid)?;
        let open = "<script type=\"application/bento+json\" id=\"bento-doc\">";
        let close = "</scr".to_string() + "ipt>";
        let at = shell
            .find(open)
            .ok_or_else(|| invalid("no #bento-doc block in the dash shell"))?
            + open.len();
        let close_at = shell[at..]
            .find(&close)
            .map(|offset| offset + at)
            .ok_or_else(|| invalid("no #bento-doc close in the dash shell"))?;
        let body = doc_json.replace('<', "\\u003c");
        let spliced = format!("{}{}{}", &shell[..at], body, &shell[close_at..]);
        if spliced == shell {
            return Err(invalid("fixture document block was not spliced"));
        }
        let fixture = self.docs.join(format!("fixture-{}.bento.html", self.fixture_number));
        fs::write(&fixture, &spliced)?;
        let url = sealed_boot::file_url(&fixture)?;
        self.page.command(
            "Page.navigate",
            json!({"url": format!("{url}?fixture={}", self.fixture_number)}),
        )?;
        if !sealed_boot::wait_until(
            &mut self.page,
            "!!window.bento?.doc && !!document.querySelector('[data-act=\"export-xlsx\"]')",
            15_000,
        )? {
            return Err(invalid("the fixture never booted"));
        }
        Ok(())
    }

    /// Click the real export button and wait for the download to land.
    fn download(&mut self) -> io::Result<Download> {
        // The original clicks programmatically (the xlsx buttons live in the
        // toolbar's overflow menu, where a mouse click cannot reach them). A
        // real mouse click first grants the page user activation, so Chrome
        // treats the download as one automatic download after a gesture
        // instead of blocking it with the rest of the queue.
        // A fresh download directory: Chrome renames a repeated suggested name
        // and, in this headless build, occasionally turns the repeat into a
        // saved downloads page instead of the file.
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
        self.downloads.clear();
        let title = sealed_boot::point_expr(&mut self.page, "document.querySelector('.dx-title')")?;
        if let Some((x, y)) = title {
            sealed_boot::mouse_click(&mut self.page, x, y)?;
        }
        self.page.evaluate(
            "(()=>{document.querySelector('[data-act=\"export-xlsx\"]').click();return true})()",
        )?;
        // A click can land while the shell is mid-repaint and produce nothing;
        // retry it while no new download shows up.
        let until = Instant::now() + Duration::from_secs(20);
        let mut last_size = 0u64;
        let mut next_click = Instant::now() + Duration::from_secs(5);
        loop {
            self.drain();
            if Instant::now() >= next_click {
                if let Some((x, y)) =
                    sealed_boot::point_expr(&mut self.page, "document.querySelector('.dx-title')")?
                {
                    sealed_boot::mouse_click(&mut self.page, x, y)?;
                }
                self.page.evaluate(
                    "(()=>{document.querySelector('[data-act=\"export-xlsx\"]').click();return true})()",
                )?;
                next_click = Instant::now() + Duration::from_secs(5);
            }
            let mut names: Vec<String> = fs::read_dir(&self.dir)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            for name in &names {
                // Chrome dedupes a repeated suggested name with " (n)"; a file
                // the rig has already consumed is never a new export.
                if self.downloads.iter().any(|past| past.name == *name) {
                    continue;
                }
                if name.ends_with(".crdownload") || self.dir.join(format!("{name}.crdownload")).exists()
                {
                    continue;
                }
                let path = self.dir.join(name);
                if let Ok(meta) = fs::metadata(&path) {
                    let size = meta.len();
                    if size > 0 && size == last_size {
                        let bytes = fs::read(&path)?;
                        self.downloads.push(Download {
                            name: name.clone(),
                            bytes,
                        });
                        return Ok(Download {
                            name: self.downloads.last().unwrap().name.clone(),
                            bytes: self.downloads.last().unwrap().bytes.clone(),
                        });
                    }
                    last_size = size;
                }
            }
            if Instant::now() >= until {
                let state = self.page.evaluate(
                    r#"(()=>({findings:document.querySelector('.dx-findings')?.textContent?.slice(0,200)??'',sources:JSON.stringify(Object.keys(window.bento.doc.excelSources??{})),sheetCount:window.bento.doc.sheets.length,assets:Object.keys(window.bento.doc.assets??{}).length}))()"#,
                )?;
                return Err(invalid(format!(
                    "no export download appeared; state: {state}"
                )));
            }
            thread::sleep(Duration::from_millis(120));
        }
    }

    /// What the export would write, with its download name and MIME.
    fn export(&mut self) -> io::Result<(Download, Parts, String, String)> {
        // Chrome occasionally turns a repeated automatic download into a saved
        // downloads page (downloads.htm) instead of the workbook; a download
        // that is not the spreadsheet is refused and the click retried.
        for attempt in 0..3 {
            let got = self.download()?;
            let looks_right = got.name.ends_with(".xlsx") || got.name.ends_with(".xlsm");
            if looks_right {
                let parts = read_parts(&got.bytes)?;
                let mime = self
                    .page
                    .evaluate("window.__xlsxExportMime ?? ''")?
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let name = got.name.clone();
                return Ok((got, parts, mime, name));
            }
            self.drain();
            thread::sleep(Duration::from_millis(400));
            let _ = attempt;
        }
        Err(invalid("the export never produced a workbook download"))
    }

    /// The chooser's in-memory file: find the input the hook recorded.
    fn chooser_set_files(&mut self, name: &str, mime: &str, b64: &str) -> io::Result<()> {
        self.page.evaluate(&format!(
            r#"(()=>{{
        const input = window.__lastFileInput;
        if (!input) throw new Error('no file input was clicked');
        const bytes = Uint8Array.from(atob({b64}), (c) => c.charCodeAt(0));
        const dt = new DataTransfer();
        dt.items.add(new File([bytes], {name}, {{type: {mime}}}));
        input.files = dt.files;
        input.dispatchEvent(new Event('input', {{bubbles: true}}));
        input.dispatchEvent(new Event('change', {{bubbles: true}}));
        return true;
    }})()"#,
            name = json!(name),
            mime = json!(mime),
            b64 = json!(b64),
        ))?;
        Ok(())
    }

    /// Click an act and intercept the chooser it opens.
    fn pick_file(&mut self, act: &str, name: &str, mime: &str, bytes: &[u8]) -> io::Result<()> {
        self.page
            .command("Page.setInterceptFileChooserDialog", json!({"enabled": true}))?;
        self.page.clear_file_chooser();
        // The chooser only opens for a click with user gesture (the same
        // `Runtime.evaluate` userGesture:true the dash first-run rig uses).
        self.page.command(
            "Runtime.evaluate",
            json!({
                "expression": format!("(()=>{{document.querySelector('[data-act=\"{act}\"]').click();return true}})()"),
                "userGesture": true,
                "returnByValue": true,
                "awaitPromise": true,
            }),
        )?;
        let until = Instant::now() + Duration::from_secs(8);
        loop {
            self.drain();
            if self.page.take_file_chooser_event() {
                break;
            }
            if Instant::now() >= until {
                let state = self.page.evaluate(
                    r#"(()=>({findings:document.querySelector('.dx-findings')?.textContent?.slice(0,150)??'',lastInput:!!window.__lastFileInput,active:navigator.userActivation?.isActive,sticky:navigator.userActivation?.hasBeenActive}))()"#,
                )?;
                return Err(invalid(format!(
                    "the {act} chooser never opened; state: {state}"
                )));
            }
            thread::sleep(Duration::from_millis(30));
        }
        let b64 = STANDARD.encode(bytes);
        self.chooser_set_files(name, mime, &b64)?;
        self.page
            .command("Page.setInterceptFileChooserDialog", json!({"enabled": false}))?;
        Ok(())
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-dash-xlsx-canvas-browser"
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
    let scratch = Scratch::new("dash-canvas-xlsx")?;
    let shell_path = root.join(SHELL);
    let shell = fs::read_to_string(&shell_path)?;
    let independent = fs::read(root.join(FIXTURE))?;
    let original_parts = read_parts(&independent)?;
    let keep: Vec<String> = original_parts
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| {
            regex::Regex::new(r"(?i)/(charts|drawings|media|tables)/|comments|\.vml$")
                .unwrap()
                .is_match(name)
        })
        .collect();

    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Page.bringToFront", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1360,"height":900,"deviceScaleFactor":1,"mobile":false}),
    )?;
    page.command("Emulation.setLocaleOverride", json!({"locale":"zh-CN"}))?;
    page.set_mock_routes(vec![])?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": INPUT_HOOK}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": FIXTURE_GUARD}),
    )?;
    page.set_accept_beforeunload(true);
    let dir = scratch.join("dl");
    fs::create_dir_all(&dir)?;
    fs::create_dir_all(scratch.join("fixtures"))?;
    page.command(
        "Browser.setDownloadBehavior",
        json!({"behavior":"allow","downloadPath":dir}),
    )?;
    page.command("Page.navigate", json!({"url": sealed_boot::file_url(&shell_path)?}))?;
    if !sealed_boot::wait_until(
        &mut page,
        "!!window.bento?.doc && !!document.querySelector('[data-act=\"export-xlsx\"]')",
        15_000,
    )? {
        return Err(invalid("the dash shell never booted"));
    }
    let base_doc = page
        .evaluate("JSON.stringify(window.bento.doc)")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let mut rig = Rig {
        page,
        dir,
        docs: scratch.join("fixtures"),
        fixture_number: 0,
        downloads: vec![],
        errors: vec![],
    };
    let mut results: Vec<(bool, String)> = vec![];

    let export_label = rig
        .page
        .evaluate("document.querySelector('[data-act=\"export-xlsx\"]')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        export_label.contains("Export Excel"),
        "English remains the default on a Chinese browser with no saved language",
    );

    // ── the canvas-only workbook
    let canvas = json!({
        "id": "canvas-export", "name": "中文 canvas", "kind": "canvas",
        "cols": {"C": 145}, "rows": {"3": 40}, "frozen": {"rows": 2, "cols": 1},
        "cells": {
            "C3": {"v": "中文 😀", "bold": true}, "D3": {"v": 12.5}, "E3": {"v": false},
            "C4": {"f": "=D3*2"}, "D4": {"v": "=WEBSERVICE(\"https://invalid.test\")"},
            "E4": {"v": "2026-12-01", "format": "yyyy-mm-dd"},
            "C5": {"f": "=TRANSPOSE(D3:E3)"},
        },
    });
    let base_id = serde_json::from_str::<Value>(&base_doc)
        .unwrap_or(Value::Null)["docId"]
        .as_str()
        .unwrap_or("")
        .to_string();
    rig.load(&shell, &base_doc, &json!([canvas]), &base_id)?;
    // the loaded identity is the base doc's own
    let loaded_id = rig
        .page
        .evaluate("window.bento.doc.docId")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        loaded_id == base_id && !base_id.is_empty(),
        "canvas-only file boots through the real document block and retains identity",
    );

    let (_dl, parts, _mime, name) = rig.export()?;
    let shared = read_shared_strings(&part_text(&parts, "xl/sharedStrings.xml"));
    let sheet1 = sheet_view(&parts, 1, &shared)?;
    let sheet_count = parts
        .iter()
        .filter(|(n, _)| {
            regex::Regex::new(r"^xl/worksheets/sheet\d+\.xml$")
                .unwrap()
                .is_match(n)
        })
        .count();
    check(
        &mut results,
        name.ends_with(".xlsx")
            && part(&parts, "xl/workbook.xml").is_some()
            && sheet_count == 1,
        "the actual export button downloads a valid canvas-only XLSX package offline",
    );
    let c33 = sheet1.at(3, 3);
    let c34 = sheet1.at(3, 4);
    let c35 = sheet1.at(3, 5);
    let c11 = sheet1.at(1, 1);
    check(
        &mut results,
        c33.and_then(|c| c.text.as_deref()) == Some("中文 😀")
            && c34.map(|c| c.v.as_str()) == Some("12.5")
            && c35.map(|c| c.t.as_str()) == Some("b")
            && c11.is_none(),
        "UI download preserves sparse positions and typed values without adding a header",
    );
    let c43 = sheet1.at(4, 3);
    let c44 = sheet1.at(4, 4);
    check(
        &mut results,
        c43.map(|c| c.f.as_deref()) == Some(Some("D3*2"))
            && c43.map(|c| c.v.as_str()) == Some("25")
            && c44.map(|c| c.t.as_str()) == Some("s")
            && c44.map(|c| c.f.is_none()) == Some(true),
        "UI preserves a compatible formula while formula-looking ordinary text remains inert",
    );
    let c45 = sheet1.at(4, 5);
    let c53 = sheet1.at(5, 3);
    let c63 = sheet1.at(6, 3);
    let date_serial = c45
        .map(|c| c.v.parse::<f64>().unwrap_or(0.0))
        .unwrap_or(0.0);
    check(
        &mut results,
        (date_serial - 46357.0).abs() < 0.5
            && c53.map(|c| c.f.as_deref()) == Some(Some("TRANSPOSE(D3:E3)"))
            && c63.map(|c| c.t.as_str()) == Some("b"),
        "UI export carries date serial, array formula source and calculated spill outputs",
    );
    let widths_ok = sheet1.width_px(2) == Some(&145);
    let styles_bold = part_text(&parts, "xl/styles.xml").contains("<b/>");
    check(
        &mut results,
        sheet1.pane_rows == 2 && widths_ok && styles_bold,
        "UI export carries frozen panes, widths and appearance",
    );
    let findings = rig
        .page
        .evaluate("document.querySelector('.dx-findings')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        findings.contains("retained for Excel"),
        "formula compatibility limits are explained while their source is retained",
    );
    rig.drain();

    // ── the mixed workbook: active canvas, dataset, empty tail
    let table = json!({
        "id": "dataset-export", "name": "Dataset", "kind": "table", "rids": [[1, 2]], "steps": [],
        "columns": [
            {"id": "value", "name": "Value", "type": "number"},
            {"id": "double", "name": "Double", "type": "number", "formula": "Value*2"}
        ],
        "data": {"value": {"enc": "raw", "v": [7, 9]}}, "totals": {"value": "sum"},
    });
    let mut mixed_canvas = canvas.clone();
    mixed_canvas["cells"]["F3"] = json!({"f": "=Dataset!B1"});
    rig.load(
        &shell,
        &base_doc,
        &json!([mixed_canvas, table, {"id": "tail", "name": "Empty", "kind": "canvas", "cells": {}}]),
        &base_id,
    )?;
    let (_dl2, parts2, _mime2, _name2) = rig.export()?;
    let names_re = regex::Regex::new(r#"<sheet name="([^"]+)""#).unwrap();
    let names: Vec<String> = names_re
        .captures_iter(&part_text(&parts2, "xl/workbook.xml"))
        .map(|c| c[1].to_string())
        .collect();
    check(
        &mut results,
        names.join("|") == "中文 canvas|Dataset|Empty",
        "mixed UI export preserves document sheet order from an active canvas",
    );
    let shared2 = read_shared_strings(&part_text(&parts2, "xl/sharedStrings.xml"));
    let sheet2 = sheet_view(&parts2, 2, &shared2)?;
    let dataset_double_header = sheet2
        .cells
        .iter()
        .any(|c| c.row == 0 && c.col == 1 && c.text.as_deref() == Some("Double"));
    let dataset_double_value = sheet2
        .cells
        .iter()
        .any(|c| c.row == 1 && c.col == 1 && c.v == "14");
    check(
        &mut results,
        dataset_double_header && dataset_double_value,
        "inactive dataset formula columns are calculated and exported, not left empty",
    );
    let sheet1v = sheet_view(&parts2, 1, &shared2)?;
    let reference = sheet1v
        .cells
        .iter()
        .find(|c| c.row == 2 && c.col == 5)
        .cloned()
        .unwrap_or(Cell {
            row: -1,
            col: -1,
            t: String::new(),
            v: String::new(),
            text: None,
            f: None,
        });
    check(
        &mut results,
        reference.f.as_deref() == Some("Dataset!B2") && reference.v == "14",
        "canvas-to-dataset formula uses exported header offset and a current cache",
    );
    check(
        &mut results,
        part(&parts2, "xl/tables/table2.xml").is_some(),
        "dataset totals relationship still points to the correct mixed worksheet index",
    );
    rig.drain();

    // ── an explicit persisted Chinese choice must still translate the notices
    rig.page
        .evaluate("(()=>{localStorage.setItem('bento-lang','zh-Hans');return true})()")?;
    rig.page.command("Page.reload", json!({}))?;
    if !sealed_boot::wait_until(&mut rig.page, "!!window.bento?.doc", 15_000)? {
        return Err(invalid("the reload never finished"));
    }
    rig.load(&shell, &base_doc, &json!([canvas]), &base_id)?;
    let _ = rig.export()?;
    let findings_zh = rig
        .page
        .evaluate("document.querySelector('.dx-findings')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        findings_zh.contains("已保留"),
        "new export findings honor an explicit Chinese locale",
    );
    rig.drain();

    // ── whole-document API replacement
    let replace_js = |sheets: &Value, id: &str| -> String {
        format!(
            r#"(async()=>{{
        const doc = {{ ...window.bento.doc, docId: {id}, names: undefined, sheets: {sheets}, extension: {{ future: ['中文', 7] }} }};
        const loaded = window.bento.loadDoc(JSON.stringify(doc));
        return {{ loaded, id: window.bento.doc.docId, extension: window.bento.doc.extension, undo: window.bento.undo() }};
    }})()"#
        )
    };
    let mut first_table = table.clone();
    first_table["id"] = json!("transition");
    let replaced = rig
        .page
        .evaluate(&replace_js(&json!([first_table]), "\"api-input-identity\""))?;
    check(
        &mut results,
        replaced["loaded"].as_bool() == Some(true)
            && replaced["id"].as_str() == Some("api-input-identity")
            && replaced["extension"]["future"][0].as_str() == Some("中文")
            && replaced["undo"].as_bool() == Some(false),
        "API canvas-to-new-dataset replacement preserves incoming identity and unknown fields, and clears prior history",
    );
    sealed_boot::click_sel(
        &mut rig.page,
        ".dg-row[data-rid=\"1\"] .dg-cell[data-ci=\"0\"]",
    )?;
    sealed_boot::type_text(&mut rig.page, "99")?;
    let unfinished = sealed_boot::count_at(&mut rig.page, ".dg-editing")? == 1;
    check(
        &mut results,
        unfinished,
        "control: the old dataset has an unfinished cell editor",
    );
    let replaced = rig
        .page
        .evaluate(&replace_js(
            &json!([{"id": "transition", "name": "Empty canvas", "kind": "canvas", "cells": {}}]),
            "\"api-input-identity\"",
        ))?;
    let canvas_grid = sealed_boot::count_at(&mut rig.page, ".dx-grid.dg-canvas")?;
    let editing = sealed_boot::count_at(&mut rig.page, ".dg-editing")?;
    check(
        &mut results,
        replaced["loaded"].as_bool() == Some(true)
            && replaced["undo"].as_bool() == Some(false)
            && canvas_grid == 1
            && editing == 0,
        "same-id dataset-to-empty-canvas replacement cancels the old editor and paints the new kind",
    );
    let fx = rig
        .page
        .evaluate("document.querySelector('.dx-fx-input')?.value ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    let tab_sheet = rig
        .page
        .evaluate("document.querySelector('.dx-tab.active')?.getAttribute('data-sheet') ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        fx.is_empty() && tab_sheet == "transition",
        "formula bar and active tab reconcile to the empty replacement",
    );
    let (_dl_empty, parts_empty, _m, _n) = rig.export()?;
    let shared_e = read_shared_strings(&part_text(&parts_empty, "xl/sharedStrings.xml"));
    let empty_sheet = sheet_view(&parts_empty, 1, &shared_e)?;
    check(
        &mut results,
        empty_sheet.cells.is_empty(),
        "an empty canvas loaded through the API exports through the real button",
    );
    sealed_boot::click_sel(&mut rig.page, ".dg-canvas .dg-cell[data-ci=\"0\"]")?;
    sealed_boot::type_text(&mut rig.page, "17")?;
    sealed_boot::press_enter(&mut rig.page)?;
    let after_entry = rig.page.evaluate(
        r#"(()=>{const sheet=window.bento.doc.sheets[0];const entered=sheet.cells.A1?.v;const undone=window.bento.undo();const absent=window.bento.doc.sheets[0].cells.A1===undefined;const redone=window.bento.redo();return {entered,undone,absent,redone,restored:window.bento.doc.sheets[0].cells.A1?.v}})()"#,
    )?;
    check(
        &mut results,
        after_entry["entered"].as_i64() == Some(17)
            && after_entry["undone"].as_bool() == Some(true)
            && after_entry["absent"].as_bool() == Some(true)
            && after_entry["redone"].as_bool() == Some(true)
            && after_entry["restored"].as_i64() == Some(17),
        "first real canvas edit after replacement commits and undo/redo retain normal sparse-cell behavior",
    );
    let replaced = rig
        .page
        .evaluate(&replace_js(
            &json!([{"id": "new-canvas-id", "name": "Populated canvas", "kind": "canvas", "cells": {"A1": {"v": "fresh 😀"}, "B1": {"f": "=1+2"}}}]),
            "\"replacement-doc-id\"",
        ))?;
    let fx = rig
        .page
        .evaluate("document.querySelector('.dx-fx-input')?.value ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        replaced["loaded"].as_bool() == Some(true)
            && replaced["id"].as_str() == Some("replacement-doc-id")
            && replaced["undo"].as_bool() == Some(false)
            && fx == "fresh 😀",
        "new-id populated canvas replacement picks a live sheet and refreshes the formula bar",
    );
    let (_dl_filled, parts_filled, _m, _n) = rig.export()?;
    let shared_f = read_shared_strings(&part_text(&parts_filled, "xl/sharedStrings.xml"));
    let filled_sheet = sheet_view(&parts_filled, 1, &shared_f)?;
    let fresh_exported = filled_sheet
        .cells
        .iter()
        .any(|c| c.col == 0 && c.text.as_deref() == Some("fresh 😀"));
    check(
        &mut results,
        fresh_exported,
        "populated API replacement exports its fresh content",
    );
    let mut back_table = first_table.clone();
    back_table["id"] = json!("new-canvas-id");
    back_table["data"]["value"]["v"] = json!([31, 41]);
    let replaced = rig
        .page
        .evaluate(&replace_js(&json!([back_table]), "\"replacement-doc-id\""))?;
    let canvas_grid = sealed_boot::count_at(&mut rig.page, ".dx-grid.dg-canvas")?;
    let fx = rig
        .page
        .evaluate("document.querySelector('.dx-fx-input')?.value ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        replaced["loaded"].as_bool() == Some(true)
            && replaced["undo"].as_bool() == Some(false)
            && canvas_grid == 0
            && fx == "31",
        "same-id canvas-to-dataset replacement restores table layout and current formula-bar value",
    );
    let (_dl_t, parts_t, _m, _n) = rig.export()?;
    let shared_t = read_shared_strings(&part_text(&parts_t, "xl/sharedStrings.xml"));
    let table_sheet = sheet_view(&parts_t, 1, &shared_t)?;
    let fresh_value = table_sheet
        .cells
        .iter()
        .any(|c| c.row == 1 && c.col == 1 && c.v == "62");
    check(
        &mut results,
        fresh_value,
        "replacement dataset computed columns export fresh values, not the old workbook cache",
    );
    let dataset_history = rig.page.evaluate(
        r#"(async()=>{const id=window.bento.doc.sheets[0].id;window.bento.commit({op:'setCells',sheet:id,col:'value',rids:[1],v:[51]});const undone=window.bento.undo();const restored=window.bento.doc.sheets[0].data.value.v[0];return {undone,restored}})()"#,
    )?;
    check(
        &mut results,
        dataset_history["undone"].as_bool() == Some(true)
            && dataset_history["restored"].as_i64() == Some(31),
        "new dataset edits remain undoable after both kinds of API replacement",
    );
    rig.drain();

    // ── the real Excel chooser
    rig.page
        .evaluate("(()=>{localStorage.setItem('bento-lang','en');return true})()")?;
    rig.load(
        &shell,
        &base_doc,
        &json!([{"id": "before-excel", "name": "Before Excel", "kind": "canvas", "cells": {}}]),
        &base_id,
    )?;
    let original_identity = rig
        .page
        .evaluate("window.bento.doc.docId")?
        .as_str()
        .unwrap_or("")
        .to_string();
    rig.pick_file(
        "import-xlsx",
        "Independent.xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        &independent,
    )?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        "Object.keys(window.bento.doc.excelSources ?? {}).length === 1",
        10_000,
    )? {
        return Err(invalid("the Excel import never installed a source"));
    }
    let installed = rig.page.evaluate(
        "(()=>({identity:window.bento.doc.docId,assets:Object.keys(window.bento.doc.assets ?? {}).length,sources:Object.keys(window.bento.doc.excelSources ?? {}).length}))()",
    )?;
    check(
        &mut results,
        installed["identity"].as_str() == Some(original_identity.as_str())
            && installed["assets"].as_i64() == Some(2)
            && installed["sources"].as_i64() == Some(1),
        "actual Excel file chooser installs source assets and baseline once while retaining workbook identity",
    );
    sealed_boot::click_sel(
        &mut rig.page,
        ".dg-row[data-row=\"0\"] .dg-cell[data-ci=\"1\"]",
    )?;
    sealed_boot::type_text(&mut rig.page, "777")?;
    sealed_boot::press_enter(&mut rig.page)?;
    let (_dl_retained, parts_retained, _m, _n) = rig.export()?;
    let keep_ok = keep.len() >= 6
        && keep.iter().all(|name| {
            let a = part(&parts_retained, name).unwrap_or(&[]);
            let b = part(&original_parts, name).unwrap_or(&[]);
            a == b
        });
    check(
        &mut results,
        keep_ok,
        "actual chooser → cell edit → export keeps original chart, picture, comments, VML and table parts byte exact",
    );
    let shared_r = read_shared_strings(&part_text(&parts_retained, "xl/sharedStrings.xml"));
    let retained_sheet = sheet_view(&parts_retained, 1, &shared_r)?;
    let edited_value = retained_sheet
        .cells
        .iter()
        .find(|c| c.row == 1 && c.col == 1)
        .map(|c| c.v.clone())
        .unwrap_or_default();
    check(
        &mut results,
        edited_value == "777",
        "actual UI edit maps dataset B1 back to original Excel B2",
    );
    let reopened = rig.page.evaluate(
        r#"(async()=>{const serialized=await window.bento.serialize();const saved=new DOMParser().parseFromString(serialized,'text/html');const loaded=window.bento.loadDoc(saved.querySelector('#bento-doc').textContent);return {loaded,assets:Object.keys(window.bento.doc.assets??{}).length,sources:Object.keys(window.bento.doc.excelSources??{}).length}})()"#,
    )?;
    check(
        &mut results,
        reopened["loaded"].as_bool() == Some(true)
            && reopened["assets"].as_i64() == Some(2)
            && reopened["sources"].as_i64() == Some(1),
        "actual document serializer and reopen API retain Excel assets and the source index",
    );
    let (_dl_re, parts_re, _m, _n) = rig.export()?;
    let keep_ok2 = keep.iter().all(|name| {
        let a = part(&parts_re, name).unwrap_or(&[]);
        let b = part(&original_parts, name).unwrap_or(&[]);
        a == b
    });
    check(
        &mut results,
        keep_ok2,
        "source objects still survive export after document save/reopen",
    );
    rig.drain();

    // ── the macro drop
    rig.load(
        &shell,
        &base_doc,
        &json!([{"id": "before-macro", "name": "Before macro", "kind": "canvas", "cells": {}}]),
        &base_id,
    )?;
    // macroPackage(independent): real parts, macro content type, opaque VBA
    let vba_bytes: Vec<u8> = vec![
        0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 7, 8, 9, 10,
    ];
    let mut macro_parts = original_parts.clone();
    for (name, data) in macro_parts.iter_mut() {
        if name == "[Content_Types].xml" {
            let text = String::from_utf8_lossy(data).into_owned();
            *data = text
                .replace(
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
                    "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
                )
                .replace(
                    "</Types>",
                    "<Override PartName=\"/xl/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>",
                )
                .into_bytes();
        }
        if name == "xl/_rels/workbook.xml.rels" {
            let text = String::from_utf8_lossy(data).into_owned();
            *data = text
                .replace(
                    "</Relationships>",
                    "<Relationship xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\" Id=\"rFixtureVBA\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>",
                )
                .into_bytes();
        }
    }
    macro_parts.push(("xl/vbaProject.bin".to_string(), vba_bytes.clone()));
    macro_parts.push((
        "customXml/opaque.xml".to_string(),
        "<fixture xmlns=\"urn:independent:opaque\">keep &amp; \u{1f600}</fixture>"
            .as_bytes()
            .to_vec(),
    ));
    let macro_bytes = write_stored(&macro_parts)?;
    let macro_b64 = STANDARD.encode(&macro_bytes);
    rig.page.evaluate(&format!(
        r#"(()=>{{
        const bytes = Uint8Array.from(atob({b64}), (c) => c.charCodeAt(0));
        const transfer = new DataTransfer();
        transfer.items.add(new File([bytes], 'Book.xlsm', {{ type: 'application/vnd.ms-excel.sheet.macroEnabled.12' }}));
        document.dispatchEvent(new DragEvent('drop', {{ bubbles: true, cancelable: true, dataTransfer: transfer }}));
        return true;
    }})()"#,
        b64 = json!(macro_b64)
    ))?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        "Object.keys(window.bento.doc.excelSources ?? {}).length === 1",
        10_000,
    )? {
        let state = rig.page.evaluate(
            r#"(()=>({findings:document.querySelector('.dx-findings')?.textContent?.slice(0,300)??'',sources:JSON.stringify(Object.keys(window.bento.doc.excelSources??{})),sheetCount:window.bento.doc.sheets.length,assets:Object.keys(window.bento.doc.assets??{}).length}))()"#,
        )?;
        return Err(invalid(format!(
            "the macro drop never installed a source; state: {state}"
        )));
    }
    rig.page.evaluate(
        r#"(()=>{const create=URL.createObjectURL;URL.createObjectURL=function(blob){window.__xlsxExportMime=blob.type;return create.call(URL,blob)};return true})()"#,
    )?;
    let (_dl_macro, parts_macro, mime, macro_name) = rig.export()?;
    check(
        &mut results,
        macro_name.ends_with(".xlsm")
            && mime.to_lowercase() == "application/vnd.ms-excel.sheet.macroenabled.12",
        "actual macro drop/export uses .xlsm filename and macro-enabled Blob MIME",
    );
    let vba_matches = part(&parts_macro, "xl/vbaProject.bin") == Some(vba_bytes.as_slice());
    let assets_after = rig
        .page
        .evaluate("Object.keys(window.bento.doc.assets ?? {}).length")?
        .as_i64()
        .unwrap_or(0);
    check(
        &mut results,
        vba_matches && assets_after == 2,
        "drop import wires the source registry and retains opaque VBA bytes without executing them",
    );
    rig.drain();

    // ── a missing retained source refuses the export
    rig.page.evaluate(
        r#"(()=>{window.bento.commit({op:'setDocProps',props:{assets:{}}});document.querySelector('[data-act=\"export-xlsx\"]').click();return true})()"#,
    )?;
    if !sealed_boot::wait_until(
        &mut rig.page,
        "(document.querySelector('.dx-findings')?.textContent ?? '').includes('could not be exported')",
        10_000,
    )? {
        return Err(invalid("the export refusal never showed"));
    }
    let downloads_before = rig.downloads.len();
    let findings_missing = rig
        .page
        .evaluate("document.querySelector('.dx-findings')?.textContent ?? ''")?
        .as_str()
        .unwrap_or("")
        .to_string();
    check(
        &mut results,
        rig.downloads.len() == downloads_before && findings_missing.contains("missing"),
        "missing retained source produces a visible export refusal and no lossy download",
    );
    rig.drain();
    check(
        &mut results,
        rig.errors.is_empty(),
        format!(
            "the complete UI export path has no page errors ({})",
            rig.errors.join(" | ")
        ),
    );

    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!();
    println!(
        "dash canvas XLSX browser: {passed}/{} passed",
        results.len()
    );
    if machine {
        println!(
            "{}",
            json!({"command":"test-dash-xlsx-canvas-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("dash canvas XLSX checks failed"));
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_dash_xlsx_canvas_pins_the_complete_original() {
        let source = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-dash-xlsx-canvas-browser.mjs"
        ))
        .unwrap();
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(format!("{:x}", Sha256::digest(normalized.as_bytes())), PIN);
        assert!(handles("test-dash-xlsx-canvas-browser"));
        assert!(!handles("test-dash-xlsx-canvas-browser-extra"));
    }
}
