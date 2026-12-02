// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Real native modules and a browser-executed original builder, without Node.
#![allow(dead_code)]
#[path = "../src/browser.rs"]
mod browser;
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
use browser::Browser;
use guestbook::*;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const OPEN: &str = "<script type=\"application/bento+json\" id=\"bento-doc\">";
const CLOSE: &str = concat!("</scr", "ipt>");
const FIXED: &str = "2026-12-02T03:04:05.006Z";
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
struct Fixture {
    parent: PathBuf,
    path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let path = parent.join(format!(
            "bentoo-guestbook-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self { parent, path }
    }
    fn blank(&self) -> PathBuf {
        let path = self.path.join("oracle.html");
        fs::write(
            &path,
            "<!doctype html><meta charset=utf-8><title>local guestbook oracle</title>",
        )
        .unwrap();
        path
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
                .starts_with("bentoo-guestbook-test-")
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
fn file_url(path: &Path) -> String {
    reqwest::Url::from_file_path(path).unwrap().into()
}
fn init(browser: &Browser, path: &Path) -> browser::Page {
    let mut page = browser.page().unwrap();
    page.command("Page.enable", json!({})).unwrap();
    page.command("Runtime.enable", json!({})).unwrap();
    page.command("Network.enable", json!({})).unwrap();
    page.command(
        "Fetch.enable",
        json!({"patterns":[{"urlPattern":"http://*"},{"urlPattern":"https://*"}]}),
    )
    .unwrap();
    page.command("Page.navigate", json!({"url":file_url(path)}))
        .unwrap();
    page.wait("document.readyState==='complete'").unwrap();
    assert_eq!(page.evaluate("(()=>{let blocked=false;try{new WebSocket('ws://127.0.0.1:9/guestbook-guard-negative-control')}catch(e){blocked=e.name==='NetworkError'}return blocked&&Array.isArray(window.__nativeBlockedWebSockets)&&__nativeBlockedWebSockets.includes('ws://127.0.0.1:9/guestbook-guard-negative-control')})()").unwrap(),true);
    page
}
fn no_network(page: &mut browser::Page) {
    for event in page.take_events() {
        assert_ne!(event["method"], "Runtime.exceptionThrown", "{event}");
        if event["method"] == "Fetch.requestPaused" {
            panic!("unexpected network request: {event}");
        }
    }
}
#[test]
fn guestbook_source_authorities_fail_closed_and_accept_only_crlf_normalization() {
    let r = root();
    check_authorities(&r).unwrap();
    check_recipe(&r).unwrap();
    let f = Fixture::new();
    fs::create_dir(f.path.join("scripts")).unwrap();
    for name in ["build-guestbook.mjs", "guestbook-deck.mjs"] {
        let original = fs::read_to_string(r.join("scripts").join(name)).unwrap();
        fs::write(
            f.path.join("scripts").join(name),
            original.replace("\r\n", "\n").replace('\n', "\r\n"),
        )
        .unwrap();
    }
    check_authorities(&f.path).unwrap();
    let path = f.path.join("scripts/guestbook-deck.mjs");
    let changed = fs::read_to_string(&path).unwrap().replace(
        "lineHeight: o.lineHeight ?? 1.3",
        "lineHeight: o.lineHeight ?? 1.4",
    );
    fs::write(path, changed).unwrap();
    assert!(check_authorities(&f.path).is_err());
    assert!(check_recipe(&f.path).is_err());
}
fn module_source(root: &Path) -> String {
    fs::read_to_string(root.join("scripts/build-guestbook.mjs"))
        .unwrap()
        .replace("\r\n", "\n")
        .lines()
        .filter(|line| !line.starts_with("import ") && !line.starts_with("#!"))
        .collect::<Vec<_>>()
        .join("\n")
}
fn run_worker(page: &mut browser::Page, source: &str) -> Value {
    page.evaluate(&format!("(()=>{{window.__guestbookResult=[];window.__guestbookErrors=[];const worker=new Worker(URL.createObjectURL(new Blob([{}],{{type:'text/javascript'}})),{{type:'module'}});worker.onmessage=e=>__guestbookResult.push(e.data);worker.onerror=e=>__guestbookErrors.push(String(e.message));return true}})()",serde_json::to_string(source).unwrap())).unwrap();
    page.wait("__guestbookResult.length>0||__guestbookErrors.length>0")
        .unwrap();
    assert_eq!(page.evaluate("__guestbookErrors").unwrap(), json!([]));
    let result = page.evaluate("__guestbookResult[0]").unwrap();
    assert_eq!(result["ok"], true, "{result}");
    result
}
fn oracle_case(
    page: &mut browser::Page,
    shell: &str,
    fonts_source: &str,
    previous: Option<&str>,
    epoch: u64,
    custom_host: bool,
) {
    let host = if custom_host {
        "wss://relay.example.invalid/prefix"
    } else {
        "wss://sync.bento.page"
    };
    let credentials = mint_credentials(host).unwrap();
    let public = credentials.public_collab();
    let owner = credentials.owner_collab();
    let doc_id = "12345678-1234-4234-8234-123456789abc";
    let mut expected = original_document(
        epoch,
        doc_id,
        public.clone(),
        extract_fonts(fonts_source).unwrap(),
        FIXED,
    );
    let public_html = splice_doc(shell, &expected).unwrap();
    expected["collab"] = owner.clone();
    let owner_html = splice_doc(shell, &expected).unwrap();
    let config = json!({"previous":previous,"epoch":epoch,"host":host,"customHost":custom_host,"defaultOut":previous.is_none()&&!custom_host,"shell":shell,"fontSource":fonts_source,"owner":owner,"public":public,"docId":doc_id,"publicHtml":public_html,"ownerHtml":owner_html,"keys":serde_json::to_string_pretty(&credentials.owner_keys(epoch)).unwrap()});
    let definition = fs::read_to_string(root().join("scripts/guestbook-deck.mjs"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut source = format!("const config={};\n", config);
    source.push_str(r#"
const NativeDate=Date;globalThis.Date=class extends NativeDate{constructor(...a){super(...(a.length?a:['2026-12-02T03:04:05.006Z']))}static now(){return NativeDate.parse('2026-12-02T03:04:05.006Z')}};
const assert=(ok,msg)=>{if(!ok)throw Error(msg)},b64=s=>Uint8Array.from(atob(s.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0));
const Buffer={from:(v,enc)=>{if(enc==='base64url')return b64(v);return {toString:encoding=>{assert(encoding==='base64','base64 encoding');return btoa(String.fromCharCode(...v))}}}};
let generated=0,signatures=0,digests=0,randoms=0,uuids=0,reads=0,mkdirs=0;
const crypto={
 subtle:{generateKey:async(algorithm,extractable,usages)=>{assert(JSON.stringify(algorithm)==='{"name":"ECDSA","namedCurve":"P-256"}'&&extractable===true&&JSON.stringify(usages)==='["sign","verify"]','keypair contract');return {publicKey:{slot:generated,private:false},privateKey:{slot:generated++,private:true}}},
 exportKey:async(format,key)=>{assert(key.slot===0||key.slot===1,'key order');assert(format===(key.private?'pkcs8':'raw'),'key export format');return b64(key.slot===0?(key.private?config.owner.ownerPriv:config.owner.owner):(key.private?config.public.invite.priv:config.public.invite.pub)).buffer},
 sign:async(algorithm,key,message)=>{assert(JSON.stringify(algorithm)==='{"name":"ECDSA","hash":"SHA-256"}'&&key.private&&key.slot===0,'signature algorithm/key');assert(new TextDecoder().decode(message)==='inv.'+config.public.invite.pub+'.writer.0','invite signed message');signatures++;return b64(config.public.invite.sig).buffer},
 digest:async(algorithm,bytes)=>{assert(algorithm==='SHA-256'&&btoa(String.fromCharCode(...bytes)).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'')===config.owner.owner,'room digest');digests++;return globalThis.crypto.subtle.digest(algorithm,bytes)}},
 getRandomValues:bytes=>{assert(bytes.length===32,'read key size');bytes.set(b64(config.public.key));randoms++;return bytes},randomUUID:()=>{uuids++;return config.docId}
};
const writes=[],archives=[],logs=[];const console={log:(...v)=>logs.push(v.join(' '))};
const targetDir=config.defaultOut?'repo/working/guestbook-live':'out',targetPath=targetDir+'/guestbook.bento.html';
const process={argv:['native','builder',...(config.defaultOut?[]:['--out',targetPath]),...(config.customHost?['--host',config.host]:[])]};
const fileURLToPath=()=> 'repo/scripts/build-guestbook.mjs',dirname=p=>p.slice(0,p.lastIndexOf('/'))||'.',join=(...p)=>p.join('/');
const existsSync=path=>{assert(path===targetPath,'existence path');return config.previous!==null};
const readFileSync=(path,encoding)=>{assert(encoding==='utf8','read encoding');reads++;if(path==='repo/slides/dist-single/Bento_Slides.bento.html')return config.shell;if(path==='repo/slides/src/fontdata.ts')return config.fontSource;if(path===targetPath&&config.previous!==null)return config.previous;throw Error('unexpected original read '+path)};
const mkdirSync=(path,options)=>{assert(JSON.stringify(options)==='{"recursive":true}'&&(path===targetDir||path==='repo/working/guestbook-epochs'),'mkdir contract');mkdirs++};
const copyFileSync=(from,to)=>{assert(from===targetPath&&to==='repo/working/guestbook-epochs/epoch-'+(config.epoch-1)+'-2026-12-02-03-04.bento.html','archive contract');archives.push(config.previous)};
const writeFileSync=(path,data)=>writes.push({path,data});
globalThis.fetch=()=>{throw Error('network forbidden')};globalThis.WebSocket=class{constructor(){throw Error('websocket forbidden')}};
"#);
    source.push_str(&definition);
    source.push('\n');
    source.push_str(&module_source(&root()));
    source.push_str(r#"
assert(generated===2&&signatures===1&&digests===1&&randoms===1&&uuids===1,'crypto call count');
assert(reads===(config.previous===null?2:3)&&mkdirs===(config.previous===null?1:2),'filesystem call count');
assert(writes.length===3&&writes[0].path===targetPath&&writes[1].path===targetDir+'/guestbook-owner.bento.html'&&writes[2].path===targetDir+'/guestbook-owner-keys.json','output names/order');
assert(writes[0].data===config.publicHtml,'FULL original public document/splice bytes');assert(writes[1].data===config.ownerHtml,'FULL original owner document/splice bytes');assert(writes[2].data===config.keys,'FULL original pretty keys JSON');
assert(archives.length===(config.previous===null?0:1)&&archives.every(b=>b===config.previous),'archive bytes');
assert(JSON.stringify(extractDoc(writes[0].data).collab)===JSON.stringify(config.public),'public membership');assert(!writes[0].data.includes(config.owner.ownerPriv),'owner key exposure');
self.postMessage({ok:true,epoch:config.epoch});
"#);
    let result = run_worker(page, &source);
    assert_eq!(result["epoch"], epoch);
    no_network(page);
}
#[test]
#[ignore = "requires native Chrome; executes complete original builder with strict local capabilities"]
fn guestbook_original_complete_builder_doc_splice_archive_and_credentials_chrome_oracle() {
    check_authorities(&root()).unwrap();
    check_recipe(&root()).unwrap();
    let f = Fixture::new();
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let mut page = init(&browser, &f.blank());
    let shell=format!("<!doctype html><meta charset=utf-8><!--exact prefix-->{OPEN}{{\"format\":\"bento/slides\",\"docId\":\"old\"}}{CLOSE}<!--exact suffix-->");
    let fonts = fs::read_to_string(root().join("slides/src/fontdata.ts")).unwrap();
    oracle_case(&mut page, &shell, &fonts, None, 1, false);
    oracle_case(
        &mut page,
        &shell,
        &fonts,
        Some("old file without epoch"),
        2,
        true,
    );
    oracle_case(
        &mut page,
        &shell,
        &fonts,
        Some("before{\"guestbookEpoch\":41}after"),
        42,
        true,
    );
    let definition = fs::read_to_string(root().join("scripts/guestbook-deck.mjs")).unwrap();
    let cases = json!([{"format":"bento/slides","docId":"preserved","html":format!("<script> & {} <!-- مرحبا 🤯",CLOSE)},{"format":"bento/slides","docId":"preserved","html":"$& $\u{0060} $' $$"}]);
    let script=format!("{}\nconst shell={},cases={};const first=spliceDoc(shell,cases[0]);if(JSON.stringify(extractDoc(first))!==JSON.stringify(cases[0])||first!=={})throw Error('hostile literal parity');let rejected=false;try{{spliceDoc(shell,cases[1])}}catch(e){{rejected=e.message==='splice failed'}}if(!rejected)throw Error('legacy replacement-dollar behavior changed');self.postMessage({{ok:true}});",definition,serde_json::to_string(&shell).unwrap(),cases,serde_json::to_string(&splice_doc(&shell,&cases[0]).unwrap()).unwrap());
    run_worker(&mut page, &script);
    // Literal dollar replacement is explicit native hardening, outside generated
    // UUID/key/host inputs; the original document value is preserved.
    assert_eq!(
        extract_doc(&splice_doc(&shell, &cases[1]).unwrap()).unwrap(),
        cases[1]
    );
}
#[test]
#[ignore = "requires native Chrome and a fresh native slides build; never contacts a relay"]
fn guestbook_real_slides_startup_browser_signature_and_private_workspace_roll() {
    let r = root();
    check_authorities(&r).unwrap();
    check_recipe(&r).unwrap();
    let native = deps::prepare(&r).unwrap();
    let build =
        frontend::build_frontend(&r, "slides", &native.esbuild, Some(&native.modules), false)
            .unwrap();
    let shell = pack::pack_html(&r, "slides", &build.html).unwrap();
    let dir = r.join("slides/dist-single");
    fs::create_dir_all(&dir).unwrap();
    let shell_path = dir.join("bentoo_slides.bento.html");
    fs::write(&shell_path, &shell).unwrap();
    let name = format!(
        "test-browser-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let options = Options {
        workspace: Some(name),
        host: "ws://127.0.0.1:9".to_string(),
        shell: None,
    };
    let first = guestbook::build(&r, &options).unwrap();
    let public = fs::read_to_string(&first.public_file).unwrap();
    let doc = extract_doc(&public).unwrap();
    let owner_html = fs::read_to_string(&first.owner_file).unwrap();
    let owner = extract_doc(&owner_html).unwrap();
    let keys: Value = serde_json::from_slice(&fs::read(&first.owner_keys_file).unwrap()).unwrap();
    pack::gate_html(&public).unwrap();
    pack::gate_html(&owner_html).unwrap();
    assert!(!public.contains(keys["ownerPriv"].as_str().unwrap()));
    assert!(doc["collab"].get("ownerPriv").is_none());
    assert!(owner["collab"].get("invite").is_none());
    assert_eq!(doc["slides"].as_array().unwrap().len(), 9);
    assert_eq!(doc["docId"], owner["docId"]);
    assert_eq!(doc["guestbookEpoch"], 1);
    assert_eq!(owner["collab"]["ownerPriv"], keys["ownerPriv"]);
    let browser = Browser::launch_with_proxy(&"127.0.0.1:9".parse().unwrap()).unwrap();
    let f = Fixture::new();
    let mut crypto_page = init(&browser, &f.blank());
    let verified=crypto_page.evaluate(&format!(r#"(async()=>{{const doc={},owner={},b=s=>Uint8Array.from(atob(s.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0)),b64=a=>btoa(String.fromCharCode(...a)).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');const algorithm={{name:'ECDSA',namedCurve:'P-256'}},sig={{name:'ECDSA',hash:'SHA-256'}},verify=await crypto.subtle.importKey('raw',b(doc.collab.owner),algorithm,true,['verify']),privateKey=await crypto.subtle.importKey('pkcs8',b(owner.ownerPriv),algorithm,true,['sign']),invite=await crypto.subtle.importKey('pkcs8',b(doc.collab.invite.priv),algorithm,true,['sign']);const message=new TextEncoder().encode('inv.'+doc.collab.invite.pub+'.writer.0'),signature=b(doc.collab.invite.sig),valid=await crypto.subtle.verify(sig,verify,signature,message),wrong=await crypto.subtle.verify(sig,verify,signature,new TextEncoder().encode('changed'));const proof=await crypto.subtle.sign(sig,privateKey,message),own=await crypto.subtle.verify(sig,verify,proof,message),invitePublic=await crypto.subtle.importKey('raw',b(doc.collab.invite.pub),algorithm,true,['verify']),inviteProof=await crypto.subtle.sign(sig,invite,message),inviteValid=await crypto.subtle.verify(sig,invitePublic,inviteProof,message);signature[0]^=1;const tampered=await crypto.subtle.verify(sig,verify,signature,message);return{{valid,wrong,tampered,own,inviteValid,commit:doc.collab.room==='ws://127.0.0.1:9/d/w'+b64(new Uint8Array(await crypto.subtle.digest('SHA-256',b(doc.collab.owner))))}}}})()"#,doc,owner["collab"])).unwrap();
    assert_eq!(
        verified,
        json!({"valid":true,"wrong":false,"tampered":false,"own":true,"inviteValid":true,"commit":true})
    );
    no_network(&mut crypto_page);
    for path in [&first.public_file, &first.owner_file] {
        let mut page = init(&browser, path);
        page.wait("!!window.bentoo?.doc&&!document.getElementById('bento-splash')")
            .unwrap();
        let state=page.evaluate("({id:window.bentoo.doc.docId,epoch:window.bentoo.doc.guestbookEpoch,slides:window.bentoo.doc.slides.length,alias:window.bento===window.bentoo,backend:window.bentoo.runtime.document.backend,ws:window.__nativeBlockedWebSockets,owner:!!window.bentoo.doc.collab.ownerPriv,invite:!!window.bentoo.doc.collab.invite})").unwrap();
        assert_eq!(state["id"], first.doc_id);
        assert_eq!(state["epoch"], 1);
        assert_eq!(state["slides"], 9);
        assert_eq!(state["alias"], true);
        assert_eq!(state["backend"], "rust-wasm");
        assert_eq!(state["owner"], path == &first.owner_file);
        assert_eq!(state["invite"], path == &first.public_file);
        assert!(state["ws"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v.as_str().unwrap().starts_with("ws://127.0.0.1:9/")));
        no_network(&mut page);
        page.command("Page.close", json!({})).unwrap();
    }
    oracle_case(
        &mut crypto_page,
        &shell,
        &fs::read_to_string(r.join("slides/src/fontdata.ts")).unwrap(),
        None,
        1,
        false,
    );
    let second = guestbook::build(&r, &options).unwrap();
    assert_eq!(second.epoch, 2);
    assert_ne!(first.doc_id, second.doc_id);
    assert_eq!(
        fs::read(second.archive.unwrap()).unwrap(),
        public.as_bytes()
    );
    assert_eq!(fs::read(&first.public_file).unwrap(), public.as_bytes());
    let parent = r.join("tools/bentoo-cli/.cache/guestbooks");
    assert_eq!(first.workspace.parent(), Some(parent.as_path()));
    assert!(first
        .workspace
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("test-browser-"));
    fs::remove_dir_all(first.workspace).unwrap();
}
