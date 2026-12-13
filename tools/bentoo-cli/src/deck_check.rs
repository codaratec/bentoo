// SPDX-License-Identifier: MIT
//! Native authoring check. The original probe uses the actual slides renderer;
//! Rust owns arguments, isolated inputs, Chrome lifetime, reports and files.
use crate::{
    artifact_output, browser::Browser, deck_assets, deps, home_web_serve::read_verified_file,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
#[path = "deck_check/probe.rs"]
mod probe;
#[path = "deck_check/snapshot.rs"]
mod snapshot;
#[cfg(test)]
#[path = "deck_check/tests.rs"]
mod tests;

const MAX_INPUT: u64 = 128 * 1024 * 1024;
const MAX_REPORT: usize = 128 * 1024 * 1024;
const PNG_PREFIX: &str = "data:image/png;base64,";
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn text(path: &Path) -> io::Result<String> {
    String::from_utf8(
        read_verified_file(path, MAX_INPUT)?
            .ok_or_else(|| invalid(format!("no such file: {}", path.display())))?,
    )
    .map_err(invalid)
}
fn absolute(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}
#[derive(Clone, Debug)]
pub struct Options {
    pub input: PathBuf,
    pub shell: Option<PathBuf>,
    pub png: Option<PathBuf>,
    pub fail_warning: bool,
    pub machine: bool,
}
fn parse(args: &[String], root: &Path) -> io::Result<(PathBuf, Options)> {
    let mut options = Options {
        input: PathBuf::new(),
        shell: None,
        png: None,
        fail_warning: false,
        machine: false,
    };
    let mut selected_root = root.to_path_buf();
    let mut seen = std::collections::BTreeSet::new();
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        match flag {
            "--json" => {
                if !seen.insert(flag) {
                    return Err(invalid("repeated --json"));
                }
                options.machine = true;
            }
            "--shell" | "--png" | "--fail-on" | "--root" => {
                if !seen.insert(flag) {
                    return Err(invalid(format!("repeated {flag}")));
                }
                at += 1;
                let value = args
                    .get(at)
                    .filter(|s| !s.starts_with("--"))
                    .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
                match flag {
                    "--shell" => options.shell = Some(absolute(Path::new(value))?),
                    "--png" => options.png = Some(absolute(Path::new(value))?),
                    "--root" => selected_root = crate::canonical_root(PathBuf::from(value))?,
                    _ => {
                        options.fail_warning = match value.as_str() {
                            "error" => false,
                            "warning" => true,
                            _ => return Err(invalid("--fail-on takes error or warning")),
                        }
                    }
                }
            }
            _ if flag.starts_with('-') => {
                return Err(invalid(format!("unknown deck-check option: {flag}")))
            }
            _ => {
                if !options.input.as_os_str().is_empty() {
                    return Err(invalid("deck-check accepts exactly one input"));
                }
                options.input = absolute(Path::new(flag))?;
            }
        }
        at += 1;
    }
    if options.input.as_os_str().is_empty() {
        return Err(invalid("usage: bentoo deck-check <deck.bento.html | doc.json> [--shell PATH] [--png DIRECTORY] [--json] [--fail-on error|warning]"));
    }
    Ok((selected_root, options))
}

struct Inputs {
    html: String,
    document: Option<String>,
    originals: BTreeMap<PathBuf, String>,
    sources: Option<snapshot::Snapshot>,
}
impl Inputs {
    fn capture(root: &Path, options: &Options) -> io::Result<Self> {
        let input = text(&options.input)?;
        let html_input = options
            .input
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("html") || s.eq_ignore_ascii_case("htm"));
        let mut originals =
            BTreeMap::from([(options.input.clone(), deck_assets::sha256(input.as_bytes()))]);
        let (html, document) = if html_input {
            (input, None)
        } else {
            serde_json::from_str::<Value>(&input)
                .map_err(|e| invalid(format!("{} is not JSON: {e}", options.input.display())))?;
            let shell = options
                .shell
                .clone()
                .unwrap_or_else(|| root.join("slides/dist-single/bentoo_slides.bento.html"));
            let html = text(&shell).map_err(|e| {
                invalid(format!(
                    "cannot read shell {}: {e}; run bentoo build --app slides, or pass --shell",
                    shell.display()
                ))
            })?;
            originals.insert(shell, deck_assets::sha256(html.as_bytes()));
            (html, Some(input))
        };
        if !html.contains("id=\"bento-doc\"") {
            return Err(invalid("input shell carries no #bento-doc block"));
        }
        Ok(Self {
            html,
            document,
            originals,
            sources: None,
        })
    }
    fn verify(&self) -> io::Result<()> {
        if let Some(sources) = &self.sources {
            sources.verify()?;
        }
        for (path, want) in &self.originals {
            if deck_assets::sha256(text(path)?.as_bytes()) != *want {
                return Err(invalid(format!(
                    "deck-check input changed: {}",
                    path.display()
                )));
            }
        }
        Ok(())
    }
}

fn new_stage() -> io::Result<deck_assets::Stage> {
    deck_assets::owned_stage(&std::env::temp_dir().canonicalize()?)
}
fn compile(
    root: &Path,
    stage: &deck_assets::Stage,
    inputs: &mut Inputs,
    png: bool,
) -> io::Result<String> {
    stage.owned()?;
    let native = deps::prepare(root)?;
    inputs.sources = Some(snapshot::Snapshot::capture(root, &stage.path)?);
    let original = root.join("scripts/bento-check.mjs");
    inputs.originals.insert(
        original.clone(),
        deck_assets::sha256(text(&original)?.as_bytes()),
    );
    let source = probe::source(root, inputs.document.as_deref(), png)?;
    let entry = stage.path.join("probe.js");
    fs::write(&entry, source)?;
    let executable = stage.path.join(if cfg!(windows) {
        "esbuild.exe"
    } else {
        "esbuild"
    });
    let bytes = read_verified_file(&native.esbuild, 64 * 1024 * 1024)?
        .ok_or_else(|| invalid("native compiler is missing"))?;
    if deck_assets::sha256(&bytes) != native.esbuild_sha256 {
        return Err(invalid(
            "native compiler bytes differ from verified archive",
        ));
    }
    fs::write(&executable, bytes)?;
    fs::set_permissions(&executable, fs::metadata(&native.esbuild)?.permissions())?;
    inputs
        .sources
        .as_ref()
        .unwrap()
        .admit_graph(&executable, &entry)?;
    let output = stage.path.join("probe-bundle.js");
    let meta = stage.path.join("probe-meta.json");
    let result = Command::new(&executable)
        .current_dir(&stage.path)
        .arg("probe.js")
        .args([
            "--bundle",
            "--format=iife",
            "--platform=browser",
            "--target=es2022",
            "--charset=utf8",
            "--loader:.css=empty",
            "--log-level=warning",
        ])
        .arg("--outfile=probe-bundle.js")
        .arg("--metafile=probe-meta.json")
        .arg("--tsconfig=slides/tsconfig.json")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .output()?;
    if !result.status.success() || !result.stderr.is_empty() {
        return Err(invalid(format!(
            "could not bundle original slide probe: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    let metadata: Value = serde_json::from_str(&text(&meta)?).map_err(invalid)?;
    inputs
        .sources
        .as_ref()
        .unwrap()
        .verify_compiler_inputs(&metadata)?;
    for path in metadata["inputs"]
        .as_object()
        .ok_or_else(|| invalid("probe has no compiler input graph"))?
        .keys()
    {
        let actual = stage.path.join(path).canonicalize()?;
        if !actual.starts_with(&stage.path) {
            return Err(invalid("probe compiler read outside its isolated sources"));
        }
    }
    inputs.verify()?;
    stage.owned()?;
    let output = text(&output)?;
    if output
        .to_ascii_lowercase()
        .contains(concat!("</scr", "ipt"))
    {
        return Err(invalid("probe bundle contains a literal script close"));
    }
    Ok(output)
}

fn inspect(html: &str, javascript: &str) -> io::Result<Value> {
    let server = crate::pins_browser::OfflineShell::new(html.to_string(), String::new())?;
    let browser = Browser::launch_with_proxy(&server.addr)?;
    let mut page = browser.page()?;
    page.set_auto_dismiss_dialogs(true);
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.allow_http_prefix(&server.origin)?;
    page.command(
        "Emulation.setDeviceMetricsOverride",
        json!({"width":1600,"height":1000,"deviceScaleFactor":1,"mobile":false}),
    )?;
    // Match the original tool's HTTP shell origin without local-file access.
    // The rejecting proxy also covers child windows and workers.
    page.command("Page.navigate", json!({"url":server.url}))?;
    page.wait(&format!(
        "location.href==={}&&!!document.getElementById('bento-doc')",
        json!(server.url)
    ))?;
    let key = crate::script_tests::terminal_registration_token()?;
    let transport = format!("const __deckKey={};", json!(key));
    page.command("Runtime.evaluate", json!({"expression":format!("(()=>{{{transport}{javascript}\n}})()"),"awaitPromise":false,"returnByValue":false}))?;
    let until = Instant::now() + Duration::from_secs(90);
    let length = loop {
        let state = page.evaluate(&format!(
            "typeof globalThis[{}]==='string'?globalThis[{}].length:null",
            json!(key),
            json!(key)
        ))?;
        if let Some(length) = state.as_u64() {
            break usize::try_from(length).map_err(invalid)?;
        }
        page.take_events();
        if Instant::now() >= until {
            return Err(invalid(
                "no report within 90s; the shell did not boot or Chrome hung",
            ));
        }
        thread::sleep(Duration::from_millis(30));
    };
    if length > MAX_REPORT {
        return Err(invalid("deck report exceeds 128 MiB budget"));
    }
    let mut encoded = String::with_capacity(length);
    let mut offset = 0;
    while offset < length {
        let chunk = page.evaluate(&format!("(()=>{{const s=globalThis[{}];let end=Math.min(s.length,{offset}+65536);if(end<s.length&&s.charCodeAt(end-1)>=0xd800&&s.charCodeAt(end-1)<=0xdbff)end--;return{{text:s.slice({offset},end),end}}}})()", json!(key)))?;
        let end = chunk["end"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|end| *end > offset && *end <= length)
            .ok_or_else(|| invalid("invalid deck report chunk position"))?;
        encoded.push_str(
            chunk["text"]
                .as_str()
                .ok_or_else(|| invalid("invalid deck report chunk"))?,
        );
        if encoded.len() > MAX_REPORT {
            return Err(invalid("deck report exceeds 128 MiB UTF-8 budget"));
        }
        offset = end;
        page.take_events();
    }
    server.denied()?;
    serde_json::from_str(&encoded).map_err(invalid)
}

fn png_bytes(value: &Value) -> io::Result<Vec<u8>> {
    let data = value
        .as_str()
        .and_then(|s| s.strip_prefix(PNG_PREFIX))
        .ok_or_else(|| invalid("probe returned an invalid PNG URL"))?;
    let bytes = STANDARD.decode(data).map_err(invalid)?;
    if bytes.len() < 33 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || &bytes[12..16] != b"IHDR" {
        return Err(invalid("probe returned a malformed PNG"));
    }
    Ok(bytes)
}
fn summary(mut report: Value, options: &Options, milliseconds: u128) -> io::Result<(Value, u8)> {
    if let Some(fatal) = report.get("fatal") {
        return Err(invalid(fatal));
    }
    let findings = report["findings"]
        .as_array()
        .ok_or_else(|| invalid("probe returned no findings array"))?
        .clone();
    let errors = findings.iter().filter(|f| f["severity"] == "error").count();
    let warnings = findings
        .iter()
        .filter(|f| f["severity"] == "warning")
        .count();
    let failed = errors > 0 || options.fail_warning && warnings > 0;
    let load = report.get("load").unwrap_or(&Value::Null);
    let overflow: Vec<_> = findings
        .iter()
        .filter(|f| matches!(f["code"].as_str(), Some("text-overflow" | "table-overflow")))
        .cloned()
        .collect();
    let out = json!({"ok":!failed,"file":options.input,"title":report["title"],"slides":report["slides"],"shown":report["shown"],"counts":report["counts"],"measured":report["measured"],"findings":findings,"overflow":overflow,"dropped":load.get("dropped").unwrap_or(&json!([])),"expanded":load.get("expanded").unwrap_or(&Value::Null),"pages":report["written_pages"].take(),"contact":report["written_contact"].take(),"ms":milliseconds});
    Ok((out, u8::from(failed)))
}
pub fn check(root: &Path, options: &Options) -> io::Result<(Value, u8)> {
    let started = Instant::now();
    let mut inputs = Inputs::capture(root, options)?;
    let stage = new_stage()?;
    let javascript = compile(root, &stage, &mut inputs, options.png.is_some())?;
    let mut report = inspect(&inputs.html, &javascript)?;
    inputs.verify()?;
    if let Some(fatal) = report.get("fatal") {
        return Err(invalid(fatal.as_str().unwrap_or("probe failed")));
    }
    let pages = report["pages"]
        .as_array()
        .ok_or_else(|| invalid("probe returned no pages"))?;
    if pages.len() > 512 {
        return Err(invalid("more than 512 PNG pages"));
    }
    let mut images = vec![];
    if options.png.is_some() {
        for (index, page) in pages.iter().enumerate() {
            images.push((format!("page-{:02}.png", index + 1), png_bytes(page)?));
        }
        if !report["contact"].is_null() {
            images.push(("contact.png".into(), png_bytes(&report["contact"])?));
        }
    }
    if images.iter().map(|(_, b)| b.len()).sum::<usize>() > MAX_REPORT {
        return Err(invalid("PNG output exceeds 128 MiB budget"));
    }
    let mut written = vec![];
    let mut contact = None;
    if let Some(directory) = &options.png {
        let held = artifact_output::ensure_directory(directory)?;
        let directory = held.path().to_path_buf();
        let protected: Vec<_> = inputs
            .originals
            .keys()
            .chain(
                inputs
                    .sources
                    .iter()
                    .flat_map(|sources| sources.original_hashes.keys()),
            )
            .cloned()
            .collect();
        for (name, bytes) in images {
            held.check()?;
            let target = directory.join(&name);
            match fs::symlink_metadata(&target) {
                Ok(_) => {
                    if crate::native_file_ops::file_link_count(&target)? != 1 {
                        return Err(invalid("PNG output refuses hard-link aliases"));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            let prior = read_verified_file(&target, 16 * 1024 * 1024)?;
            artifact_output::write_artifact_unaliased(
                root,
                &target,
                &bytes,
                prior.as_deref(),
                &protected,
                Some(&directory.join(".bentoo-artifact-history")),
                &mut || {
                    inputs.verify()?;
                    held.check()
                },
            )?;
            if name == "contact.png" {
                contact = Some(target);
            } else {
                written.push(target);
            }
        }
    }
    report["written_pages"] = json!(written);
    report["written_contact"] = json!(contact);
    summary(report, options, started.elapsed().as_millis())
}
fn human(out: &Value, options: &Options) {
    println!(
        "bentoo check — {}",
        out["title"].as_str().unwrap_or("document")
    );
    println!(
        "  {} slides ({} shown), {} errors, {} warnings, {} ms",
        out["slides"], out["shown"], out["counts"]["error"], out["counts"]["warning"], out["ms"]
    );
    if let Some(dropped) = out["dropped"].as_array() {
        for item in dropped {
            println!(
                "  dropped {}  {}",
                item["path"].as_str().unwrap_or(""),
                item["reason"].as_str().unwrap_or("")
            );
        }
    }
    if let Some(expanded) = out["expanded"].as_u64() {
        println!("  compact expansion filled {expanded} fields");
    }
    if let Some(findings) = out["findings"].as_array() {
        for f in findings {
            println!(
                "  {} {} [{}] [{}]: {}{}",
                f["severity"].as_str().unwrap_or(""),
                f["code"].as_str().unwrap_or(""),
                f["slide"].as_str().unwrap_or("document"),
                f["element"].as_str().unwrap_or(""),
                f["message"].as_str().unwrap_or(""),
                f["path"]
                    .as_str()
                    .map_or(String::new(), |p| format!(" ({p})"))
            );
        }
    }
    if let Some(directory) = &options.png {
        println!(
            "  images: {} pages in {}{}",
            out["pages"].as_array().map_or(0, Vec::len),
            directory.display(),
            if out["contact"].is_null() {
                ""
            } else {
                " + contact.png"
            }
        );
    }
    println!(
        "{} (--fail-on {})",
        if out["ok"] == true { "OK" } else { "FAILED" },
        if options.fail_warning {
            "warning"
        } else {
            "error"
        }
    );
}
pub fn run(args: &[String], root: &Path) -> u8 {
    // Every path derived from the root is a verified native read, which refuses
    // `.` and `..` by spelling. The dispatcher's default root is spelled
    // `<crate>/../..` unless the working directory is the repository, as
    // `--root` already is, so it is resolved before anything is derived from it.
    let result = crate::canonical_root(root.to_path_buf()).and_then(|root| {
        parse(args, &root).and_then(|(root, options)| {
            let (out, exit) = check(&root, &options)?;
            if options.machine {
                println!("{}", serde_json::to_string_pretty(&out).map_err(invalid)?);
            } else {
                human(&out, &options);
            }
            Ok(exit)
        })
    });
    match result {
        Ok(exit) => exit,
        Err(error) => {
            if args.iter().any(|s| s == "--json") {
                println!("{}", json!({"ok":false,"fatal":error.to_string()}));
            } else {
                eprintln!("bentoo check: {error}");
            }
            2
        }
    }
}
