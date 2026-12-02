// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
#![allow(dead_code)]
#[path = "../src/browser.rs"]
mod browser;
#[path = "../src/deck_assets.rs"]
mod deck_assets;
#[path = "../src/deps.rs"]
mod deps;
#[path = "../src/frontend.rs"]
mod frontend;
#[path = "../src/guestbook.rs"]
mod guestbook;
#[path = "../src/pack.rs"]
mod pack;
#[path = "../recipe_hash.rs"]
mod recipe_hash;
#[path = "../src/runtime.rs"]
mod runtime;
use base64::{engine::general_purpose::STANDARD, Engine};
use browser::Browser;
use deck_assets::*;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
struct Fixture {
    path: PathBuf,
    parent: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "bentoo-deck-roundtrip-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        guestbook::private_dir(&path).unwrap();
        Self { path, parent }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.path.parent() == Some(self.parent.as_path())
            && self
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("bentoo-deck-roundtrip-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn init(browser: &Browser, path: &Path) -> browser::Page {
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    // Exercise the documented viewer Offline mode, including long-running
    // font loads, without changing the document or disabling app features.
    page.command("Page.addScriptToEvaluateOnNewDocument",json!({"source":"localStorage.setItem('bento-offline','on');window.__deckOfflineSetup=localStorage.getItem('bento-offline')==='on';"})).unwrap();
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command(
        "Page.navigate",
        json!({"url":reqwest::Url::from_file_path(path).unwrap().as_str()}),
    )
    .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    assert_eq!(page.evaluate("window.__deckOfflineSetup").unwrap(), true);
    assert_eq!(page.evaluate("(()=>{let refused=false;try{new WebSocket('ws://127.0.0.1:9/deck-guard-probe')}catch(e){refused=e.name==='NetworkError'}return refused&&__nativeBlockedWebSockets.includes('ws://127.0.0.1:9/deck-guard-probe')})()").unwrap(),true);
    page
}
fn no_network(page: &mut browser::Page) {
    for e in page.take_events() {
        assert_ne!(e["method"], "Runtime.exceptionThrown", "{e}");
        assert_ne!(e["method"], "Fetch.requestPaused", "{e}");
    }
}
fn inverse_branding_html(kind: Kind, html: &str) -> std::io::Result<String> {
    let open = "<script type=\"application/bento+json\" id=\"bento-doc\">";
    let close = concat!("</scr", "ipt>");
    let from = html
        .find(open)
        .ok_or_else(|| std::io::Error::other("no original document opening"))?
        + open.len();
    let to = html[from..]
        .find(close)
        .ok_or_else(|| std::io::Error::other("no original document closing"))?
        + from;
    let changes: &[(&str, &str)] = match kind {
        Kind::NotFound => &[("working bentoo deck", "working Bento deck")],
        Kind::Announcement => &[
            ("actual bentoo editor", "actual Bento editor"),
            ("SHOW HN — bentoo/suite", "SHOW HN — BENTO/SUITE"),
            (
                "that is bentoo’s native transition",
                "that is Bento’s native transition",
            ),
        ],
        _ => &[],
    };
    let mut body = html[from..to].to_string();
    for (from, to) in changes {
        if body.matches(from).count() != 1 {
            return Err(std::io::Error::other(
                "inverse branding must affect exactly one reviewed literal",
            ));
        }
        body = body.replacen(from, to, 1);
    }
    // Preserve EVERY actual byte outside the exact approved literals, including
    // the opening/closing block, whitespace, shell, comments and payloads.
    Ok(format!("{}{}{}", &html[..from], body, &html[to..]))
}
fn original_oracle(
    page: &mut browser::Page,
    snapshot: &Snapshot,
    kind: Kind,
    modified: &str,
    workspace: &Path,
    mutant: Option<(&str, &str)>,
) -> std::io::Result<Value> {
    let mut expected = BTreeMap::new();
    for file in kind.files() {
        let actual = match mutant {
            Some((name, html)) if name == file => html.to_string(),
            _ => fs::read_to_string(workspace.join(file))?,
        };
        let html = inverse_branding_html(kind, &actual)?;
        let doc = guestbook::extract_doc(&html)?;
        expected.insert(
            file,
            json!({"html":sha256(&html),"document":sha256(doc.to_string()),"bytes":html.len()}),
        );
    }
    let binary: BTreeMap<_, _> = MEDIA
        .iter()
        .filter_map(|path| {
            snapshot
                .inputs
                .get(*path)
                .map(|b| (format!("repo/{path}"), STANDARD.encode(b)))
        })
        .collect();
    let context = json!({"kind":kind.name(),"modified":modified,"shell":snapshot.shell,"fontSource":String::from_utf8(snapshot.inputs["slides/src/fontdata.ts"].clone()).unwrap(),"binary":binary,"expected":expected});
    let mut script = format!("const context={};\n", context);
    script.push_str(r#"
const NativeDate=Date;globalThis.Date=class extends NativeDate{constructor(...a){super(...(a.length?a:[context.modified]))}static now(){return NativeDate.parse(context.modified)}};
const denied=[],reads=[],writes=[],dirs=[],fail=name=>{denied.push(name);throw Error(name)},assert=(ok,message)=>{if(!ok)throw Error(message)};
globalThis.fetch=()=>fail('fetch');globalThis.WebSocket=class{constructor(){fail('WebSocket')}};globalThis.importScripts=()=>fail('importScripts');
const process={argv:['native','original']},fileURLToPath=()=> 'repo/scripts/original.mjs',dirname=p=>p.slice(0,p.lastIndexOf('/'))||'.',join=(...p)=>p.join('/');
const readFileSync=(path,encoding)=>{reads.push(path);if(path==='repo/slides/dist-single/Bento_Slides.bento.html'){assert(encoding==='utf8','shell encoding');return context.shell}if(path==='repo/slides/src/fontdata.ts'){assert(encoding==='utf8','font source encoding');return context.fontSource}if(Object.hasOwn(context.binary,path)){assert(encoding===undefined,'binary encoding');return{toString:encoding=>{assert(encoding==='base64','base64 asset encoding');return context.binary[path]}}}return fail('unknown original read '+path)};
const mkdirSync=(path,options)=>{assert(context.kind==='gallery'&&path==='repo/working'&&JSON.stringify(options)==='{"recursive":true}','original mkdir');dirs.push(path)};
const writeFileSync=(path,html)=>{assert(path.startsWith('repo/working/'),'original output boundary');const file=path.slice('repo/working/'.length);assert(Object.hasOwn(context.expected,file),'original filename');writes.push({file,html})};
const console={log:()=>{}};
"#);
    let source = String::from_utf8(
        snapshot.inputs[AUTHORITIES[match kind {
            Kind::Gallery => 0,
            Kind::NotFound => 1,
            Kind::Announcement => 2,
            _ => unreachable!(),
        }]
        .0]
            .clone(),
    )
    .unwrap();
    script.push_str(
        &source
            .replace("\r\n", "\n")
            .lines()
            .filter(|s| !s.starts_with("import ") && !s.starts_with("#!"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    script.push_str(r#"
const hash=async text=>Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(text)))).map(b=>b.toString(16).padStart(2,'0')).join('');
assert(writes.length===Object.keys(context.expected).length&&dirs.length===(context.kind==='gallery'?1:0),'full original output count');
for(const {file,html} of writes){const expected=context.expected[file];assert(await hash(html)===expected.html,'FULL original HTML '+file);const m=html.match(/<script type="application\/bento\+json" id="bento-doc">\s*([\s\S]*?)\s*<\/script>/);assert(!!m,'original plaintext splice');const doc=JSON.parse(m[1]);assert(await hash(JSON.stringify(doc))===expected.document,'FULL original JSON '+file);assert(new TextEncoder().encode(html).length===expected.bytes,'UTF8 output bytes '+file);assert(doc.template===true&&!('docId'in doc)&&!('collab'in doc),'original template identity');}
const expectedReads=['repo/slides/dist-single/Bento_Slides.bento.html','repo/slides/src/fontdata.ts',...(context.kind==='gallery'?Object.keys(context.binary):[])].sort();assert(JSON.stringify(reads.sort())===JSON.stringify(expectedReads),'complete original input closure');
self.postMessage({ok:true,denied,files:writes.map(w=>w.file)});
"#);
    let result = execute(page, &script)?;
    assert_eq!(result["files"], json!(kind.files()));
    no_network(page);
    Ok(result)
}
#[test]
#[ignore = "requires native Chrome and native esbuild; six complete original builder and saved-file round trips"]
fn decks_all_six_original_outputs_assets_template_identity_and_save_reopen() {
    let r = root();
    check_authorities(&r).unwrap();
    check_recipe(&r).unwrap();
    let native = deps::prepare(&r).unwrap();
    let frontend =
        frontend::build_frontend(&r, "slides", &native.esbuild, Some(&native.modules), false)
            .unwrap();
    let shell = pack::pack_html(&r, "slides", &frontend.html).unwrap();
    let dir = r.join("slides/dist-single");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("bentoo_slides.bento.html"), shell).unwrap();
    let name = format!(
        "test-six-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let options = Options {
        workspace: Some(name.clone()),
        kind: Kind::All,
        shell: None,
    };
    let report = build(&r, &options).unwrap();
    assert_eq!(report.artifacts.len(), 6);
    assert_eq!(report.inputs.len(), 20);
    assert_eq!(
        report
            .artifacts
            .iter()
            .map(|a| a.slides)
            .collect::<Vec<_>>(),
        [7, 5, 8, 6, 2, 8]
    );
    let manifest = fs::read(&report.manifest).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&manifest).unwrap(),
        serde_json::to_value(&report).unwrap()
    );
    // Repeated names never replace an existing bundle, even one owned by us.
    assert!(build(&r, &options).is_err());
    assert_eq!(fs::read(&report.manifest).unwrap(), manifest);
    let snapshot = Snapshot::capture(&r, Kind::All, None).unwrap();
    for input in &report.inputs {
        assert_eq!(sha256(&snapshot.inputs[&input.path]), input.sha256);
    }
    let fixture = Fixture::new();
    let blank = fixture.path.join("oracle.html");
    fs::write(
        &blank,
        "<!doctype html><meta charset=utf-8><title>deck oracle</title>",
    )
    .unwrap();
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut oracle = init(&browser, &blank);
    for kind in [Kind::Gallery, Kind::NotFound, Kind::Announcement] {
        original_oracle(
            &mut oracle,
            &snapshot,
            kind,
            &report.modified,
            &report.workspace,
            None,
        )
        .unwrap();
    }
    let original = fs::read_to_string(report.workspace.join("404.bento.html")).unwrap();
    for mutant in [
        format!("<!--outside-doc-mutant-->{original}"),
        format!("{original}\n "),
    ] {
        assert!(original_oracle(
            &mut oracle,
            &snapshot,
            Kind::NotFound,
            &report.modified,
            &report.workspace,
            Some(("404.bento.html", &mutant))
        )
        .is_err());
    }
    let mut identities = std::collections::BTreeSet::new();
    for artifact in &report.artifacts {
        let path = report.workspace.join(&artifact.file);
        let html = fs::read_to_string(&path).unwrap();
        assert_eq!(sha256(&html), artifact.sha256);
        assert_eq!(html.len() as u64, artifact.bytes);
        pack::gate_html(&html).unwrap();
        let source_doc = guestbook::extract_doc(&html).unwrap();
        validate_document(&source_doc).unwrap();
        assert_eq!(sha256(source_doc.to_string()), artifact.document_sha256);
        let mut first = init(&browser, &path);
        first
            .wait("!!window.bentoo?.doc&&!document.getElementById('bento-splash')")
            .unwrap();
        let first_state=first.evaluate("({id:window.bentoo.doc.docId,title:window.bentoo.doc.title,slides:window.bentoo.doc.slides.length,template:!!window.bentoo.doc.template,backend:window.bentoo.runtime.document.backend,locale:window.bentoo.i18n.locale(),online:window.bentoo.sync.online(),ws:window.__nativeBlockedWebSockets})").unwrap();
        assert_eq!(first_state["title"], source_doc["title"]);
        assert_eq!(first_state["slides"], artifact.slides);
        assert_eq!(first_state["template"], false);
        assert_eq!(first_state["backend"], "rust-wasm");
        assert_eq!(first_state["locale"], "en");
        // on:true credentials are minted asynchronously, while fresh template
        // sessions remain ineligible for automatic connection.
        assert_eq!(first_state["online"], "off");
        assert!(first_state["ws"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v == "ws://127.0.0.1:9/deck-guard-probe"));
        let id = first_state["id"].as_str().unwrap().to_string();
        assert!(!id.is_empty());
        assert!(identities.insert(id.clone()));
        let mut second = init(&browser, &path);
        second
            .wait("!!window.bentoo?.doc&&!document.getElementById('bento-splash')")
            .unwrap();
        let second_id = second.evaluate("window.bentoo.doc.docId").unwrap();
        assert_ne!(second_id, id);
        assert!(identities.insert(second_id.as_str().unwrap().to_string()));
        no_network(&mut second);
        second.command("Page.close", json!({})).unwrap();
        let edited = format!("native saved — {}", source_doc["title"].as_str().unwrap());
        assert_eq!(first.evaluate(&format!("(()=>{{const title=document.querySelector('.ed-title');title.value={};title.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()",json!(edited))).unwrap(),true);
        first
            .wait(&format!("window.bentoo.doc.title==={}", json!(edited)))
            .unwrap();
        let saved = first.evaluate("window.bentoo.serialize()").unwrap();
        let saved = saved.as_str().unwrap();
        pack::gate_html(saved).unwrap();
        let saved_doc = guestbook::extract_doc(saved).unwrap();
        let saved_runtime = pack::runtime_javascript(saved).unwrap();
        assert_eq!(saved_doc["docId"], id);
        assert_ne!(saved_doc["template"], true);
        // Existing save logic deduplicates the shell's two built-in faces.
        // Other media and custom fonts must keep their exact embedded bytes.
        for (key, value) in source_doc["assets"].as_object().unwrap() {
            let builtin = if value == &snapshot.fonts["fraunces"] {
                Some("builtin:fraunces-900")
            } else if value == &snapshot.fonts["instrument"] {
                Some("builtin:instrument-sans")
            } else {
                None
            };
            if let Some(builtin) = builtin {
                assert!(
                    saved_runtime.contains(value.as_str().unwrap()),
                    "saved runtime lost exact built-in font bytes: {builtin}"
                );
                let original = source_doc["fonts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|f| f["asset"] == key.as_str())
                    .unwrap();
                assert!(saved_doc["fonts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["family"] == original["family"] && f["asset"] == builtin));
                assert!(saved_doc["assets"].get(key).is_none());
            } else {
                let actual = saved_doc["assets"][key]
                    .as_str()
                    .unwrap_or_else(|| panic!("saved {} lost asset {key}", artifact.file));
                assert_eq!(
                    sha256(actual),
                    sha256(value.as_str().unwrap()),
                    "saved asset bytes: {} / {key}",
                    artifact.file
                );
            }
        }
        assert_eq!(
            saved_doc["slides"].as_array().unwrap().len(),
            artifact.slides
        );
        let saved_path = fixture.path.join(format!("saved-{}", &artifact.file));
        fs::write(&saved_path, saved).unwrap();
        no_network(&mut first);
        first.command("Page.close", json!({})).unwrap();
        let mut reopened = init(&browser, &saved_path);
        reopened
            .wait("!!window.bentoo?.doc&&!document.getElementById('bento-splash')")
            .unwrap();
        let state=reopened.evaluate("({id:window.bentoo.doc.docId,title:window.bentoo.doc.title,slides:window.bentoo.doc.slides.length,backend:window.bentoo.runtime.document.backend})").unwrap();
        assert_eq!(state["id"], id);
        assert_eq!(state["title"], edited);
        assert_eq!(state["slides"], artifact.slides);
        assert_eq!(state["backend"], "rust-wasm");
        let actual_fonts=reopened.evaluate(r#"(async()=>{const style=document.getElementById('bento-fonts');if(!style?.sheet)throw Error('missing actual embedded font rules');const results=[];for(const rule of style.sheet.cssRules){const family=rule.style.getPropertyValue('font-family').trim().replace(/^["']|["']$/g,''),weight=rule.style.getPropertyValue('font-weight').trim(),src=rule.style.getPropertyValue('src').trim(),m=src.match(/^url\(["']?(data:[^"')]+)["']?\)$/);if(!m)throw Error('actual saved font did not resolve to embedded data');const loaded=await document.fonts.load(weight.split(/\s+/).at(-1)+' 16px '+JSON.stringify(family));const hash=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',new TextEncoder().encode(m[1])))).map(b=>b.toString(16).padStart(2,'0')).join('');results.push({family,weight,hash,loaded:loaded.length>0&&loaded.every(f=>f.status==='loaded')})}await document.fonts.ready;return results})()"#).unwrap();
        let expected_fonts:Vec<Value>=source_doc["fonts"].as_array().unwrap().iter().map(|f|json!({"family":f["family"],"weight":f["weight"],"hash":sha256(source_doc["assets"][f["asset"].as_str().unwrap()].as_str().unwrap()),"loaded":true})).collect();
        assert_eq!(
            actual_fonts,
            json!(expected_fonts),
            "saved font byte hashes and actual browser loading: {}",
            artifact.file
        );
        no_network(&mut reopened);
        reopened.command("Page.close", json!({})).unwrap();
    }
    assert_eq!(identities.len(), 12);
    // Mutating the consumed snapshot changes the embedded URI and receipt,
    // while rechecking it against the actual files refuses the stale snapshot.
    let mut changed = snapshot.clone();
    let path = "scripts/gallery-photos/signal-press.jpg";
    let bytes = changed.inputs.get_mut(path).unwrap();
    // A valid JFIF density metadata edit, rather than corrupting JPEG payload.
    assert_eq!(&bytes[6..11], b"JFIF\0");
    bytes[15] ^= 1;
    let encoded = format!("data:image/jpeg;base64,{}", STANDARD.encode(&*bytes));
    assert_ne!(
        changed
            .receipt()
            .iter()
            .find(|i| i.path == path)
            .unwrap()
            .sha256,
        snapshot
            .receipt()
            .iter()
            .find(|i| i.path == path)
            .unwrap()
            .sha256
    );
    assert!(changed.recheck(&r).is_err());
    let result = execute(
        &mut oracle,
        &worker_source(&changed, Kind::Gallery, &report.modified).unwrap(),
    )
    .unwrap();
    let doc: Value =
        serde_json::from_str(result["documents"][0]["json"].as_str().unwrap()).unwrap();
    assert_eq!(doc["assets"]["ph-press"], encoded);
    changed.inputs.remove(path);
    assert!(execute(
        &mut oracle,
        &worker_source(&changed, Kind::Gallery, &report.modified).unwrap()
    )
    .is_err());
    // No real disk write occurs for unsupported output or malformed inputs.
    assert!(Snapshot::capture(
        &r,
        Kind::All,
        Some(&r.join("working/the-announcement.bento.html"))
    )
    .is_err());
    assert_eq!(fs::read(&report.manifest).unwrap(), manifest);
    let parent = r.join("tools/bentoo-cli/.cache/deck-assets");
    assert_eq!(report.workspace.parent(), Some(parent.as_path()));
    assert_eq!(
        report.workspace.file_name().unwrap().to_str().unwrap(),
        name
    );
    fs::remove_dir_all(report.workspace).unwrap();
}
