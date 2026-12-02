// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native release asset generation. Authoritative browser schema code stays the
//! source of truth; Rust stages inputs, drives Chrome, verifies bytes and writes.
use crate::{browser::Browser, deps, frontend};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn invalid(s: impl std::fmt::Display) -> io::Error {
    io::Error::other(s.to_string())
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let f = fs::File::open(path)?;
    if !f.metadata()?.is_file() || f.metadata()?.len() > limit {
        return Err(invalid("codegen input is not a bounded regular file"));
    }
    let mut bytes = vec![];
    f.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("codegen input exceeded its budget"));
    }
    Ok(bytes)
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn handles(command: &str) -> bool {
    matches!(command, "schema" | "site-assets")
}
pub fn run(args: &[String]) -> io::Result<()> {
    let command = &args[0];
    if args.len() == 2 && matches!(args[1].as_str(), "--help" | "-h") {
        println!(
            "{}",
            if command == "schema" {
                "bentoo schema [--check] [--out DIRECTORY] [--root PATH]\nGenerates the authoritative slides schema; published version snapshots stay frozen."
            } else {
                "bentoo site-assets --shell PATH --out DIRECTORY [--root PATH]\nBuilds the landing page and its static root assets; does not publish or build gallery/QR pages."
            }
        );
        return Ok(());
    }
    let mut root = crate::default_root()?;
    let mut output = None;
    let mut shell = None;
    let mut check = false;
    let mut seen = std::collections::BTreeSet::new();
    let mut at = 1;
    while at < args.len() {
        let flag = args[at].as_str();
        if !seen.insert(flag) {
            return Err(invalid(format!("duplicate {flag}")));
        }
        if flag == "--check" && command == "schema" {
            check = true;
            at += 1;
            continue;
        }
        if !(matches!(flag, "--root" | "--out") || flag == "--shell" && command == "site-assets") {
            return Err(invalid(format!("unknown {command} option {flag}")));
        }
        let value = args
            .get(at + 1)
            .filter(|s| !s.starts_with("--"))
            .ok_or_else(|| invalid(format!("{flag} needs a value")))?;
        match flag {
            "--root" => root = value.into(),
            "--out" => output = Some(PathBuf::from(value)),
            "--shell" => shell = Some(PathBuf::from(value)),
            _ => unreachable!(),
        }
        at += 2;
    }
    let root = crate::canonical_root(root)?;
    if command == "schema" {
        let dir = root.join(output.unwrap_or_else(|| "schema".into()));
        let generated = schema_text(&root)?;
        if check {
            let current = String::from_utf8(read(&dir.join("slides.json"), 4 * 1024 * 1024)?)
                .map_err(invalid)?;
            if current.replace("\r\n", "\n") != generated.body {
                return Err(invalid("slides.json is stale; run bentoo schema"));
            }
            println!(
                "slides schema: current ({} definitions, version {})",
                generated.definitions, generated.version
            );
        } else {
            let frozen = write_schema(&root, &dir, &generated)?;
            if frozen {
                println!("slides schema: updated current schema; kept the published {} snapshot unchanged",generated.version);
            } else {
                println!(
                    "slides schema: wrote current and version {} snapshot",
                    generated.version
                );
            }
        }
    } else {
        let shell = root.join(shell.ok_or_else(|| invalid("site-assets requires --shell"))?);
        let out = root.join(output.ok_or_else(|| invalid("site-assets requires --out"))?);
        landing(&root, &shell, &out)?;
        println!(
            "site assets: {} (landing, og.png, robots.txt, sitemap.xml)",
            out.display()
        );
    }
    Ok(())
}

pub struct Schema {
    pub body: String,
    pub version: String,
    pub definitions: usize,
}
pub fn schema_text(root: &Path) -> io::Result<Schema> {
    let tools = deps::prepare(root)?;
    let stage = frontend::Stage::new()?;
    let mut copied = BTreeMap::new();
    for app in ["slides", "kernel"] {
        frontend::copy_tree(
            &root.join(app).join("src"),
            &stage.path.join(app).join("src"),
            &mut copied,
        )?;
    }
    let package = root.join("slides/package.json");
    let package_bytes = read(&package, 1024 * 1024)?;
    let metadata: Value = serde_json::from_slice(&package_bytes).map_err(invalid)?;
    let version = metadata["version"]
        .as_str()
        .filter(|v| valid_version(v))
        .ok_or_else(|| invalid("slides version must be a safe semantic version"))?
        .to_string();
    copied.insert(package, digest(&package_bytes));
    let entry = stage.path.join("schema-entry.ts");
    fs::write(&entry,format!("import {{buildSchema}} from './slides/src/schema.ts';\nself.postMessage({{kind:'schema',body:JSON.stringify(buildSchema({}),null,2)+'\\n'}});",serde_json::to_string(&version).map_err(invalid)?))?;
    let mut allowed = BTreeMap::new();
    for (source, hash) in &copied {
        if source != &root.join("slides/package.json") {
            allowed.insert(
                stage
                    .path
                    .join(source.strip_prefix(root).map_err(invalid)?)
                    .canonicalize()?,
                hash.clone(),
            );
        }
    }
    allowed.insert(entry.canonicalize()?, digest(&fs::read(&entry)?));
    let out = stage.path.join("schema.js");
    let meta = stage.path.join("meta.json");
    let bundled = Command::new(&tools.esbuild)
        .current_dir(&stage.path)
        .arg(&entry)
        .args([
            "--bundle",
            "--format=esm",
            "--platform=browser",
            "--target=chrome120",
            "--loader:.css=empty",
            "--log-level=warning",
        ])
        .arg(format!("--outfile={}", out.display()))
        .arg(format!("--metafile={}", meta.display()))
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .output()?;
    if !bundled.status.success() {
        return Err(invalid(format!(
            "native schema bundle: {}",
            String::from_utf8_lossy(&bundled.stderr)
        )));
    }
    let manifest: Value = serde_json::from_slice(&fs::read(meta)?).map_err(invalid)?;
    validate_inputs(&manifest, &stage.path, &allowed)?;
    for output in manifest["outputs"]
        .as_object()
        .filter(|v| v.len() == 1)
        .ok_or_else(|| invalid("schema bundle must have one output"))?
        .values()
    {
        if output["imports"].as_array().is_none_or(|v| !v.is_empty())
            || output["exports"].as_array().is_none_or(|v| !v.is_empty())
        {
            return Err(invalid("schema bundle retains an unresolved module"));
        }
    }
    let bundle = fs::read_to_string(out)?;
    let worker=format!("const send=self.postMessage.bind(self);for(const n of ['fetch','WebSocket','XMLHttpRequest','EventSource','WebTransport','Worker','importScripts','BroadcastChannel','MessageChannel','setTimeout','setInterval','requestAnimationFrame','requestIdleCallback'])Object.defineProperty(self,n,{{value:function(){{send({{kind:'error',error:'unsupported schema capability '+n}});throw Error(n)}}}});self.addEventListener('error',e=>send({{kind:'error',error:String(e.message)}}));self.addEventListener('unhandledrejection',e=>send({{kind:'error',error:String(e.reason)}}));self.addEventListener('securitypolicyviolation',e=>send({{kind:'error',error:'schema CSP '+e.violatedDirective}}));try{{\n{bundle}\n}}catch(e){{send({{kind:'error',error:String(e.stack||e)}})}}");
    let browser = Browser::launch()?;
    let mut page = browser.page()?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    let holder = stage.path.join("schema.html");
    fs::write(&holder,"<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src blob: 'wasm-unsafe-eval'; worker-src blob:; connect-src 'none'\">")?;
    let url = reqwest::Url::from_file_path(&holder).map_err(|_| invalid("schema holder URL"))?;
    page.command("Page.navigate", json!({"url":url.as_str()}))?;
    page.wait("document.readyState==='complete'")?;
    let payload = serde_json::to_string(&worker).map_err(invalid)?;
    page.evaluate(&format!("window.__schemaResults=[];window.__schemaErrors=[];window.__schemaWorker=new Worker(URL.createObjectURL(new Blob([{payload}],{{type:'text/javascript'}})),{{type:'module'}});__schemaWorker.onmessage=e=>__schemaResults.push(e.data);__schemaWorker.onerror=e=>__schemaErrors.push(String(e.message));true"))?;
    page.wait("__schemaResults.length>0||__schemaErrors.length>0")?;
    page.evaluate("new Promise(resolve=>setTimeout(()=>resolve(true),100))")?;
    let result = page.evaluate("({results:__schemaResults,errors:__schemaErrors})")?;
    page.evaluate("__schemaWorker.terminate();true")?;
    if result["errors"].as_array().is_none_or(|v| !v.is_empty())
        || result["results"].as_array().is_none_or(|v| v.len() != 1)
        || result["results"][0]["kind"] != "schema"
    {
        return Err(invalid(format!("schema generation failed: {result}")));
    }
    for event in page.take_events() {
        if event["method"] == "Runtime.exceptionThrown"
            || event["params"]["request"]["url"]
                .as_str()
                .is_some_and(|u| u.starts_with("http:") || u.starts_with("https:"))
        {
            return Err(invalid(
                "schema generation raised an error or attempted network",
            ));
        }
    }
    let body = result["results"][0]["body"]
        .as_str()
        .filter(|b| b.len() <= 4 * 1024 * 1024)
        .ok_or_else(|| invalid("schema result exceeds its budget"))?
        .to_string();
    let schema: Value = serde_json::from_str(&body).map_err(invalid)?;
    let definitions = schema["$defs"]
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("schema result has no definitions"))?
        .len();
    for (path, hash) in copied {
        if digest(&fs::read(path)?) != hash {
            return Err(invalid("schema inputs changed during generation"));
        }
    }
    Ok(Schema {
        body,
        version,
        definitions,
    })
}

fn validate_inputs(
    manifest: &Value,
    stage: &Path,
    allowed: &BTreeMap<PathBuf, String>,
) -> io::Result<()> {
    for input in manifest["inputs"]
        .as_object()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("schema bundle has no inputs"))?
        .keys()
    {
        let path = stage.join(input).canonicalize()?;
        if !path.starts_with(stage) {
            return Err(invalid("schema import escaped staged sources"));
        }
        let expected = allowed
            .get(&path)
            .ok_or_else(|| invalid("schema bundle consumed unowned source"))?;
        if digest(&fs::read(path)?) != *expected {
            return Err(invalid("staged schema source changed"));
        }
    }
    Ok(())
}

fn tagged(root: &Path, tag: &str) -> io::Result<bool> {
    let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
    let result = Command::new(git)
        .arg("-C")
        .arg(crate::build_receipt::native_path(root))
        .args([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/tags/{tag}"),
        ])
        .output()?;
    match result.status.code() {
        Some(0) => Ok(true),
        Some(1) => {
            let result =
                Command::new(std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into()))
                    .arg("-C")
                    .arg(crate::build_receipt::native_path(root))
                    .args(["rev-parse", "--is-shallow-repository"])
                    .output()?;
            if !result.status.success() || String::from_utf8_lossy(&result.stdout).trim() != "false"
            {
                return Err(invalid(
                    "cannot rule out a published schema tag in shallow or incomplete history",
                ));
            }
            Ok(false)
        }
        _ => Err(invalid(
            "cannot determine whether the schema snapshot is published",
        )),
    }
}
fn valid_version(value: &str) -> bool {
    value.len()<=256 && Regex::new(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$").unwrap().is_match(value)
}
fn write_schema(root: &Path, dir: &Path, schema: &Schema) -> io::Result<bool> {
    if !valid_version(&schema.version) {
        return Err(invalid("schema snapshot version is unsafe"));
    }
    let pinned = dir.join(format!("slides-{}.json", schema.version));
    let frozen = pinned.exists()
        && read(&pinned, 4 * 1024 * 1024)? != schema.body.as_bytes()
        && tagged(root, &format!("v{}", schema.version))?;
    write_atomic(&dir.join("slides.json"), schema.body.as_bytes())?;
    if !frozen {
        write_atomic(&pinned, schema.body.as_bytes())?;
    }
    Ok(frozen)
}
fn landing(root: &Path, shell: &Path, out: &Path) -> io::Result<()> {
    let mut inputs = BTreeMap::new();
    let mut load = |path: &Path, limit| -> io::Result<Vec<u8>> {
        let bytes = read(path, limit)?;
        inputs.insert(path.to_path_buf(), digest(&bytes));
        Ok(bytes)
    };
    let font = String::from_utf8(load(&root.join("slides/src/fontdata.ts"), 8 * 1024 * 1024)?)
        .map_err(invalid)?;
    let mut html = String::from_utf8(load(&root.join("site-src/landing.html"), 4 * 1024 * 1024)?)
        .map_err(invalid)?;
    for (placeholder, name) in [
        ("__FRAUNCES__", "FRAUNCES_900"),
        ("__INSTRUMENT__", "INSTRUMENT_VAR"),
    ] {
        let pattern = format!(r"export const {name}\s*=\s*'(data:[^']+)'");
        let data = Regex::new(&pattern)
            .map_err(invalid)?
            .captures(&font)
            .ok_or_else(|| invalid(format!("missing embedded font {name}")))?
            .get(1)
            .unwrap()
            .as_str();
        if data.contains(['<', '>', '\r', '\n']) {
            return Err(invalid("embedded font is not safe in a template"));
        }
        html = html.replacen(placeholder, data, 1);
    }
    for (placeholder, file) in [
        ("__PH_PRESS__", "press.jpg"),
        ("__PH_VASE1__", "vase1.jpg"),
        ("__PH_VASE2__", "vase2.jpg"),
        ("__PH_VASE3__", "vase3.jpg"),
        ("__PH_STARS__", "stars.jpg"),
        ("__PH_FAIR__", "fair.jpg"),
        ("__PH_FAIRWIDE__", "fairwide.jpg"),
    ] {
        let bytes = load(
            &root.join("scripts/gallery-photos/thumbs").join(file),
            4 * 1024 * 1024,
        )?;
        html = html.replacen(
            placeholder,
            &format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)),
            1,
        );
    }
    let shell_bytes = load(shell, 128 * 1024 * 1024)?;
    let kb = ((shell_bytes.len() + 5120) / 10240) * 10;
    html = html.replacen("__SHELL_KB__", &kb.to_string(), 1);
    if Regex::new(r"__(FRAUNCES|INSTRUMENT|PH_[A-Z0-9]+|SHELL_KB)__")
        .unwrap()
        .is_match(&html)
    {
        return Err(invalid("unreplaced landing template placeholder"));
    }
    let mut outputs = BTreeMap::from([("index.html", html.into_bytes())]);
    for name in ["og.png", "robots.txt", "sitemap.xml"] {
        outputs.insert(
            name,
            load(&root.join("site-src").join(name), 8 * 1024 * 1024)?,
        );
    }
    for (path, hash) in inputs {
        if digest(&read(&path, 128 * 1024 * 1024)?) != hash {
            return Err(invalid("site inputs changed while generating assets"));
        }
    }
    for (name, body) in outputs {
        write_atomic(&out.join(name), &body)?;
    }
    Ok(())
}
fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid("output has no parent"))?;
    let mut ancestor = PathBuf::new();
    for component in parent.components() {
        ancestor.push(component);
        if matches!(component, std::path::Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&ancestor) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(invalid("output ancestor is a link"))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    fs::create_dir_all(parent)?;
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err(invalid("output is not a regular file"));
        }
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_nanos();
    let temporary = parent.join(format!(
        ".bentoo-codegen-{}-{nonce}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_input_including_authored_entry_is_bound() {
        let stage = frontend::Stage::new().unwrap();
        let outside = frontend::Stage::new().unwrap();
        let entry = stage.path.join("entry.ts");
        fs::write(&entry, "original").unwrap();
        let allowed = BTreeMap::from([(entry.canonicalize().unwrap(), digest(b"original"))]);
        let manifest = json!({"inputs":{"entry.ts":{}}});
        assert!(validate_inputs(&manifest, &stage.path, &allowed).is_ok());
        fs::write(&entry, "forged").unwrap();
        assert!(validate_inputs(&manifest, &stage.path, &allowed).is_err());
        fs::write(stage.path.join("unknown.ts"), "unknown").unwrap();
        assert!(
            validate_inputs(&json!({"inputs":{"unknown.ts":{}}}), &stage.path, &allowed).is_err()
        );
        let external = outside.path.join("outside.ts");
        fs::write(&external, "external").unwrap();
        assert!(validate_inputs(
            &json!({"inputs":{external.to_str().unwrap():{}}}),
            &stage.path,
            &allowed
        )
        .is_err());
    }
    #[test]
    fn native_landing_and_assets_use_current_shell_bytes_and_leave_unknown_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let stage = frontend::Stage::new().unwrap();
        let shell = stage.path.join("shell.html");
        fs::write(&shell, vec![b'x'; 105 * 1024]).unwrap();
        let out = stage.path.join("site");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("keep.txt"), "retained").unwrap();
        landing(&root, &shell, &out).unwrap();
        let html = fs::read_to_string(out.join("index.html")).unwrap();
        assert!(!html.contains("__PH_"));
        assert!(!html.contains("__FRAUNCES__"));
        assert!(html.contains("one file · ~110 KB"));
        assert_eq!(
            fs::read_to_string(out.join("keep.txt")).unwrap(),
            "retained"
        );
        for name in ["og.png", "robots.txt", "sitemap.xml"] {
            assert_eq!(
                fs::read(out.join(name)).unwrap(),
                fs::read(root.join("site-src").join(name)).unwrap()
            );
        }
    }
    #[test]
    fn generated_output_refuses_links_and_replaces_only_its_exact_file() {
        let stage = frontend::Stage::new().unwrap();
        let target = stage.path.join("result");
        write_atomic(&target, b"first").unwrap();
        write_atomic(&target, b"second").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"second");
        assert!(write_atomic(&stage.path, b"bad").is_err());
        let link = stage.path.join("link");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&target, &link);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&target, &link);
        if linked.is_ok() {
            assert!(write_atomic(&link, b"do not follow").is_err());
            assert_eq!(fs::read(&target).unwrap(), b"second");
        }
    }
    #[test]
    fn published_schema_snapshot_is_frozen_while_current_updates() {
        let stage = frontend::Stage::new().unwrap();
        let root = &stage.path;
        let git = std::env::var_os("BENTOO_GIT").unwrap_or_else(|| "git".into());
        let invoke = |args: &[&str]| {
            let r = Command::new(&git)
                .arg("-C")
                .arg(crate::build_receipt::native_path(root))
                .args(args)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            String::from_utf8(r.stdout).unwrap()
        };
        invoke(&["init", "--quiet"]);
        fs::write(root.join("object"), "schema fixture").unwrap();
        let sha = invoke(&["hash-object", "-w", "object"]);
        let dir = root.join("schema");
        fs::create_dir(&dir).unwrap();
        let pinned = dir.join("slides-1.2.3.json");
        fs::write(&pinned, "published").unwrap();
        invoke(&["update-ref", "refs/tags/v1.2.3", sha.trim()]);
        let schema = Schema {
            body: "next".into(),
            version: "1.2.3".into(),
            definitions: 1,
        };
        assert!(write_schema(root, &dir, &schema).unwrap());
        assert_eq!(fs::read_to_string(&pinned).unwrap(), "published");
        assert_eq!(fs::read_to_string(dir.join("slides.json")).unwrap(), "next");
        invoke(&["update-ref", "-d", "refs/tags/v1.2.3"]);
        assert!(!write_schema(root, &dir, &schema).unwrap());
        assert_eq!(fs::read_to_string(&pinned).unwrap(), "next");
        invoke(&["update-ref", "refs/tags/v1.2.3", sha.trim()]);
        assert!(!write_schema(root, &dir, &schema).unwrap());
        assert!(valid_version("1.2.3-beta.1+build.4"));
        assert!(!valid_version("../../outside"));
    }
    #[test]
    #[ignore = "requires native tools and Chrome; executes authoritative schema without Node"]
    fn browser_schema_matches_the_committed_authoritative_schema() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let generated = schema_text(&root).unwrap();
        let committed = fs::read_to_string(root.join("schema/slides.json")).unwrap();
        assert!(
            generated.body == committed.replace("\r\n", "\n"),
            "generated schema differs from committed schema after working-tree EOL normalization"
        );
        assert!(generated.definitions > 20);
    }
}
