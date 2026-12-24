// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the packaged slides agent-safe reads browser rig.
//! Every sharing key is minted by WebCrypto in Chrome; the pinned fixture deck
//! is spliced into a temporary copy of the real shell and driven over CDP.
use crate::browser::{Browser, Page};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path, thread, time::Duration};

const SOURCE: &str = "scripts/test-slides-agent-reads-browser.mjs";
const PIN: &str = "d2f3707d0f7b30cfaff45402db019e183f786e2950b106e60580980a792402b7";
const SHELL: &str = "slides/dist-single/Bento_Slides.bento.html";
const CLIPBOARD: &str = r#"window.__clip=[];
const w=(t)=>{window.__clip.push(String(t));return Promise.resolve()};
Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
  writeText:w,readText:()=>Promise.resolve(window.__clip.at(-1)??''),
  write:()=>Promise.resolve(),read:()=>Promise.resolve([])}});"#;
const FIXTURE: &str = r#"(async()=>{
  const {subtle}=globalThis.crypto;
  const b64u=(b)=>{const a=new Uint8Array(b);let s='';for(const x of a)s+=String.fromCharCode(x);return btoa(s).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'')};
  const bytes=(s)=>Uint8Array.from(atob(s.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0));
  const pair=async()=>{
    const k=await subtle.generateKey({name:'ECDSA',namedCurve:'P-256'},true,['sign','verify']);
    return {k,pub:b64u(await subtle.exportKey('raw',k.publicKey)),priv:b64u(await subtle.exportKey('pkcs8',k.privateKey))};
  };
  const sign=async(key,txt)=>b64u(await subtle.sign({name:'ECDSA',hash:'SHA-256'},key,new TextEncoder().encode(txt)));
  const owner=await pair(),writer=await pair(),inv=await pair(),aud=await pair();
  const commit=b64u(await subtle.digest('SHA-256',bytes(owner.pub)));
  const rand32=()=>b64u(crypto.getRandomValues(new Uint8Array(32)));
  const roomKey=rand32(),showKey=rand32(),embKey=rand32();
  const collab={
    room:`ws://127.0.0.1:1/d/w${commit}`,key:roomKey,on:true,v:2,role:'writer',
    owner:owner.pub,ownerPriv:owner.priv,
    writerPub:writer.pub,writerPriv:writer.priv,
    invite:{pub:inv.pub,priv:inv.priv,role:'writer',sig:await sign(owner.k.privateKey,`inv.${inv.pub}.writer.0`)},
    audience:{invite:{pub:aud.pub,priv:aud.priv,role:'audience',sig:await sign(owner.k.privateKey,`inv.${aud.pub}.audience.0`)},key:showKey}
  };
  const doc={format:'bento/slides',version:1,title:'Fixture deck',docId:'fixture-docid-0001',
    size:{width:1280,height:720},
    theme:{background:'#101418',color:'#F2F0EA',accent:'#FF9E8A',fontFamily:'system-ui, sans-serif'},
    slides:[{id:'s1',background:'#101418',transition:'none',notes:'n',elements:[
      {id:'t1',type:'text',x:96,y:260,w:1088,h:160,rotation:0,opacity:1,html:'Hello',fontSize:88,
        fontFamily:'system-ui, sans-serif',fontWeight:800,color:'#F2F0EA',align:'left',valign:'top',lineHeight:1.1},
      {id:'e1',type:'embed',x:96,y:450,w:300,h:150,rotation:0,opacity:1,app:'bento/dash',
        view:'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>',
        doc:{format:'bento/dash',title:'Inner sheet',docId:'emb-docid-0002',collab:{room:'ws://127.0.0.1:1/d/rEMB',key:embKey}}}
    ]}],collab};
  const secrets={roomKey,ownerPriv:owner.priv,writerPriv:writer.priv,invitePriv:inv.priv,
    audienceInvitePriv:aud.priv,showKey,embeddedRoomKey:embKey,room:collab.room,
    embeddedRoom:'ws://127.0.0.1:1/d/rEMB',embeddedDocId:'emb-docid-0002'};
  return JSON.stringify({doc,secrets});
})()"#;
const DOCID: &str = "fixture-docid-0001";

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
fn text_of(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
fn carried(secrets: &BTreeMap<String, String>, text: &str) -> Vec<String> {
    secrets
        .iter()
        .filter(|(_, v)| !text.is_empty() && text.contains(v.as_str()))
        .map(|(k, _)| k.clone())
        .collect()
}
fn none(
    results: &mut Vec<(bool, String)>,
    secrets: &BTreeMap<String, String>,
    label: &str,
    text: &str,
) {
    let hit = carried(secrets, text);
    check(
        results,
        hit.is_empty(),
        format!(
            "{label} carries no sharing key{}",
            if hit.is_empty() {
                String::new()
            } else {
                format!(" (carries: {})", hit.join(", "))
            }
        ),
    );
}
fn has_content(results: &mut Vec<(bool, String)>, label: &str, text: &str) {
    check(
        results,
        !text.is_empty()
            && text.contains("Fixture deck")
            && text.contains("Hello")
            && text.contains("Inner sheet")
            && text.contains(DOCID),
        format!("{label} still carries the deck (title, text, embedded content, docId)"),
    );
}
fn settle(page: &mut Page, millis: u64) -> io::Result<()> {
    page.evaluate(&format!("new Promise(r=>setTimeout(r,{millis}))"))?;
    Ok(())
}
fn eval(page: &mut Page, expression: &str) -> io::Result<String> {
    Ok(text_of(&page.evaluate(expression)?))
}
fn menu_item(page: &mut Page, label: &str) -> io::Result<bool> {
    Ok(page
        .evaluate(&format!(
            r#"(()=>{{const menu=document.querySelector('.ed-file-menu'),wrap=menu?.closest('.ed-dropdown');
              if(!wrap)return false;
              if(!wrap.classList.contains('open'))wrap.querySelector(':scope > :not(.ed-menu)')?.click();
              const el=[...menu.querySelectorAll('button')].find(n=>n.textContent.trim().startsWith({}));
              if(!el)return false;el.click();wrap.classList.remove('open');return true;}})()"#,
            json!(label)
        ))?
        .as_bool()
        .unwrap_or(false))
}
fn escape_key(page: &mut Page) -> io::Result<()> {
    for kind in ["keyDown", "keyUp"] {
        page.command(
            "Input.dispatchKeyEvent",
            json!({"type":kind,"key":"Escape","code":"Escape","windowsVirtualKeyCode":27,"nativeVirtualKeyCode":27,"modifiers":0}),
        )?;
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}
fn sans_sync(collab: &str) -> String {
    match serde_json::from_str::<Value>(collab) {
        Ok(mut value) => {
            if let Some(object) = value.as_object_mut() {
                object.remove("sync");
            }
            value.to_string()
        }
        Err(_) => collab.to_string(),
    }
}

pub fn handles(command: &str) -> bool {
    command == "test-slides-agent-reads-browser"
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
            "slides agent reads original source changed; review its complete body before updating the pin",
        ));
    }
    let shell = root.join(SHELL).canonicalize().map_err(|_| {
        invalid("slides packaged shell is missing; build it with bentoo build --app slides first")
    })?;
    let shell_source = fs::read_to_string(&shell)?;
    let open = "<script type=\"application/bento+json\" id=\"bento-doc\">";
    let at = shell_source
        .find(open)
        .ok_or_else(|| invalid("no #bento-doc block in the packaged slides shell"))?;
    let end = shell_source[at + open.len()..]
        .find("</script>")
        .map(|i| at + open.len() + i)
        .ok_or_else(|| invalid("unterminated #bento-doc block in the packaged slides shell"))?;

    let browser = Browser::launch()?;
    let mut generator = browser.page()?;
    generator.set_mock_routes(vec![(
        "http://127.0.0.1:9/".into(),
        200,
        "text/html; charset=utf-8".into(),
        b"<!doctype html><title>fixture generator</title>".to_vec(),
    )])?;
    generator.command("Page.navigate", json!({"url":"http://127.0.0.1:9/"}))?;
    generator.wait("!!window.crypto?.subtle")?;
    let built: Value = serde_json::from_str(&eval(&mut generator, FIXTURE)?)?;
    let doc = built["doc"].to_string().replace('<', "\\u003c");
    let mut secrets = BTreeMap::new();
    for (key, value) in built["secrets"]
        .as_object()
        .unwrap_or(&serde_json::Map::new())
    {
        secrets.insert(key.clone(), text_of(value));
    }
    let scratch = std::env::temp_dir().join(format!(
        "bentoo-agent-reads-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_nanos()
    ));
    fs::create_dir(&scratch)?;
    let fixture = scratch.join("fixture.bento.html");
    fs::write(
        &fixture,
        format!(
            "{}{}{}",
            &shell_source[..at + open.len()],
            doc,
            &shell_source[end..]
        ),
    )?;
    let url = reqwest::Url::from_file_path(&fixture)
        .map_err(|_| invalid("invalid fixture path"))?
        .to_string();

    let mut results = vec![];
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source":CLIPBOARD}),
    )?;
    page.set_mock_routes(vec![])?;
    page.command("Page.navigate", json!({"url":url}))?;
    page.wait("!!window.bento?.doc && !!document.querySelector('.ed-topbar')")?;
    settle(&mut page, 800)?;

    println!("\npositive control");
    let live = eval(&mut page, "JSON.stringify(window.bento.doc)")?;
    let ctl = carried(&secrets, &live);
    let missing: Vec<&String> = secrets.keys().filter(|key| !ctl.contains(key)).collect();
    check(
        &mut results,
        missing.is_empty(),
        format!(
            "the booted store carries every key in the fixture ({}/{}){}",
            ctl.len(),
            secrets.len(),
            if missing.is_empty() {
                String::new()
            } else {
                format!(
                    " missing: {}",
                    missing
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        ),
    );
    let live_collab = eval(&mut page, "JSON.stringify(window.bento.doc.collab)")?;

    println!("\nagent reads");
    let read = eval(&mut page, "JSON.stringify(window.bento.read())")?;
    none(&mut results, &secrets, "read()", &read);
    has_content(&mut results, "read()", &read);
    check(
        &mut results,
        !serde_json::from_str::<Value>(&read)
            .map_err(invalid)?
            .as_object()
            .unwrap_or(&serde_json::Map::new())
            .contains_key("collab"),
        "read() has no collab key at all",
    );
    let read_c = eval(
        &mut page,
        "JSON.stringify(window.bento.read({compact:true}))",
    )?;
    none(&mut results, &secrets, "read({ compact: true })", &read_c);
    check(
        &mut results,
        serde_json::from_str::<Value>(&read_c).map_err(invalid)?["compact"] == true
            && read_c.contains("Hello"),
        "read({ compact: true }) is the compact form of the deck",
    );
    let compact = eval(&mut page, "window.bento.compact()")?;
    none(&mut results, &secrets, "compact()", &compact);
    has_content(&mut results, "compact()", &compact);
    check(
        &mut results,
        page.evaluate(
            "window.bento.read()!==window.bento.doc && window.bento.read().slides!==window.bento.doc.slides",
        )? == true,
        "read() is a detached copy, not the live object",
    );
    page.evaluate(
        "(()=>{const r=window.bento.read();r.title='changed by caller';r.slides.length=0})()",
    )?;
    check(
        &mut results,
        page.evaluate(
            "window.bento.doc.title==='Fixture deck' && window.bento.doc.slides.length===1",
        )? == true,
        "changing what read() returned changes nothing in the deck",
    );

    println!("\nraw reads stay raw (documented: they carry the keys)");
    check(
        &mut results,
        carried(&secrets, &live).contains(&"roomKey".to_string())
            && carried(&secrets, &live).contains(&"ownerPriv".to_string()),
        "doc carries the keys",
    );
    let ser = eval(&mut page, "window.bento.serialize()")?;
    check(
        &mut results,
        carried(&secrets, &ser).contains(&"roomKey".to_string())
            && carried(&secrets, &ser).contains(&"ownerPriv".to_string()),
        "serialize() carries the keys (it is the file)",
    );
    let after_ser = eval(&mut page, "JSON.stringify(window.bento.read())")?;
    none(
        &mut results,
        &secrets,
        "read() after serialize() stamped the sync state",
        &after_ser,
    );
    check(
        &mut results,
        !after_ser.contains("\"sync\""),
        "and carries no sync state",
    );

    println!("\nmenu copies (the same strip)");
    let mut clips: BTreeMap<String, String> = BTreeMap::new();
    for label in ["Copy document JSON", "Copy compact JSON (for agents)"] {
        let n0 = page.evaluate("window.__clip.length")?.as_u64().unwrap_or(0);
        let clicked = menu_item(&mut page, label)?;
        settle(&mut page, 300)?;
        let got = eval(
            &mut page,
            &format!("JSON.stringify(window.__clip.slice({n0}))"),
        )?;
        let count = serde_json::from_str::<Vec<Value>>(&got)
            .map_err(invalid)?
            .len();
        check(
            &mut results,
            clicked && count == 1,
            format!("\"{label}\" wrote the clipboard once ({count})"),
        );
        let value = eval(&mut page, &format!("window.__clip[{n0}] ?? ''"))?;
        clips.insert(label.to_string(), value.clone());
        none(&mut results, &secrets, &format!("\"{label}\""), &value);
        has_content(&mut results, &format!("\"{label}\""), &value);
        escape_key(&mut page)?;
    }
    {
        let now = eval(&mut page, "JSON.stringify(window.bento.read())")?;
        let now_obj: Value = serde_json::from_str(&now).map_err(invalid)?;
        let clip_obj: Value =
            serde_json::from_str(clips["Copy document JSON"].as_str()).map_err(invalid)?;
        let empty = serde_json::Map::new();
        let diff: Vec<String> = now_obj
            .as_object()
            .unwrap_or(&empty)
            .keys()
            .filter(|key| now_obj[*key] != clip_obj[*key])
            .cloned()
            .collect();
        check(
            &mut results,
            diff.is_empty(),
            format!(
                "read() and \"Copy document JSON\" are the same copy{}",
                if diff.is_empty() {
                    String::new()
                } else {
                    format!(" (differ in: {})", diff.join(", "))
                }
            ),
        );
    }

    println!("\nvalidate()");
    let v = eval(&mut page, "JSON.stringify(window.bento.validate())")?;
    none(&mut results, &secrets, "validate()", &v);
    let shapes = [
        ("owner file", "(c)=>c"),
        (
            "read-only copy",
            "(c)=>({room:c.room,key:c.key,on:true,v:2,owner:c.owner,writerPub:c.writerPub,role:'reader'})",
        ),
        (
            "unsigned (legacy) room",
            "(c)=>({room:'ws://127.0.0.1:1/d/rLEGACY',key:c.key,on:true})",
        ),
        (
            "presenter file (audience store, no private halves)",
            "(c)=>({room:c.room,key:c.key,on:true,v:2,owner:c.owner,role:'writer',audience:c.audience})",
        ),
    ];
    let unsigned_re = regex::Regex::new(r"unsigned room[^;]*write").map_err(invalid)?;
    for (label, src) in shapes {
        let msgs = eval(
            &mut page,
            &format!(
                r#"(()=>{{const d=JSON.parse(JSON.stringify(window.bento.doc));
                  d.collab=({src})(d.collab);
                  return JSON.stringify(window.bento.validate(d).findings.filter(f=>f.code==='collab-secrets-present').map(f=>f.message));}})()"#
            ),
        )?;
        let list: Vec<String> = serde_json::from_str(&msgs).map_err(invalid)?;
        check(
            &mut results,
            list.len() == 1,
            format!("validate() reports a {label}"),
        );
        let msg = list.first().map(String::as_str).unwrap_or("");
        if label == "read-only copy" {
            check(
                &mut results,
                msg.contains("read-only copy still carries the room key"),
                "…and says a read-only copy is not key-free",
            );
        }
        if label.starts_with("unsigned") {
            check(
                &mut results,
                unsigned_re.is_match(msg),
                "…and says the key writes to an unsigned room",
            );
        }
        if label.starts_with("presenter") {
            check(
                &mut results,
                msg.contains("audience"),
                "…and names the audience store",
            );
        }
        none(
            &mut results,
            &secrets,
            &format!("validate() message for a {label}"),
            &list.join("\n"),
        );
    }
    check(
        &mut results,
        eval(
            &mut page,
            "(()=>{const d=JSON.parse(JSON.stringify(window.bento.doc));delete d.collab;return window.bento.validate(d).findings.filter(f=>f.code==='collab-secrets-present').length})()",
        )? == "0",
        "validate() is silent on a deck with no collab",
    );

    println!("\nloadDoc / Replace from JSON keep the open deck's session");
    let state = |page: &mut Page| -> io::Result<(String, String, String)> {
        let value = page.evaluate(
            "({collab:JSON.stringify(window.bento.doc.collab??null),docId:window.bento.doc.docId,title:window.bento.doc.title})",
        )?;
        Ok((
            text_of(&value["collab"]),
            text_of(&value["docId"]),
            text_of(&value["title"]),
        ))
    };
    let kept = |results: &mut Vec<(bool, String)>,
                page: &mut Page,
                label: &str,
                title: &str|
     -> io::Result<()> {
        let (collab, doc_id, got_title) = state(page)?;
        check(
            results,
            got_title == title
                && sans_sync(&collab) == sans_sync(&live_collab)
                && doc_id == DOCID,
            format!(
                "{label}: content replaced, collab and docId kept (title={got_title}, docId={doc_id})"
            ),
        );
        Ok(())
    };
    let with_title = |txt: &str, title: &str| -> io::Result<String> {
        let mut value: Value = serde_json::from_str(txt).map_err(invalid)?;
        value["title"] = json!(title);
        Ok(value.to_string())
    };
    let l1 = with_title(&after_ser, "L1")?;
    check(
        &mut results,
        page.evaluate(&format!("!!window.bento.loadDoc({})", json!(l1)))? == true,
        "loadDoc(read()) is accepted",
    );
    kept(&mut results, &mut page, "loadDoc(read())", "L1")?;
    let l2 = with_title(&compact, "L2")?;
    check(
        &mut results,
        page.evaluate(&format!("!!window.bento.loadDoc({})", json!(l2)))? == true,
        "loadDoc(compact()) is accepted",
    );
    kept(&mut results, &mut page, "loadDoc(compact())", "L2")?;
    let bare = json!({
        "format":"bento/slides","title":"L3","size":{"width":1280,"height":720},
        "theme":{"background":"#000","color":"#fff","accent":"#f80","fontFamily":"system-ui"},
        "slides":[{"id":"z1","elements":[]}]
    })
    .to_string();
    check(
        &mut results,
        !bare.contains("collab") && !bare.contains("docId"),
        "the minimal document has NO collab and NO docId key (absent-field case)",
    );
    check(
        &mut results,
        page.evaluate(&format!("!!window.bento.loadDoc({})", json!(bare)))? == true,
        "loadDoc(minimal document) is accepted",
    );
    kept(
        &mut results,
        &mut page,
        "loadDoc(document with no collab/docId keys)",
        "L3",
    )?;

    let replace_ui = |page: &mut Page, text: &str| -> io::Result<bool> {
        let clicked = menu_item(page, "Replace from JSON")?;
        page.wait("!!document.querySelector('textarea.ed-about-json')")?;
        page.evaluate(&format!(
            r#"(()=>{{const t=document.querySelector('textarea.ed-about-json');
              t.value={};t.dispatchEvent(new Event('input',{{bubbles:true}}));
              [...document.querySelectorAll('.ed-about button')].find(b=>b.classList.contains('ed-btn-primary')).click()}})()"#,
            json!(text)
        ))?;
        settle(page, 400)?;
        page.evaluate("document.querySelector('.ed-about-overlay')?.remove()")?;
        Ok(clicked)
    };
    let u1 = with_title(&clips["Copy document JSON"], "U1")?;
    let opened = replace_ui(&mut page, &u1)?;
    check(&mut results, opened, "Replace from JSON opened");
    kept(
        &mut results,
        &mut page,
        "Replace from JSON with the copied document",
        "U1",
    )?;
    let u2 = with_title(&clips["Copy compact JSON (for agents)"], "U2")?;
    replace_ui(&mut page, &u2)?;
    kept(
        &mut results,
        &mut page,
        "Replace from JSON with the compact copy",
        "U2",
    )?;
    let u3 = r##"{"format":"bento/slides","title":"U3","size":{"width":1280,"height":720},"theme":{"background":"#000","color":"#fff","accent":"#f80","fontFamily":"system-ui"},"slides":[{"id":"z1","elements":[]}]}"##.to_string();
    replace_ui(&mut page, &u3)?;
    kept(
        &mut results,
        &mut page,
        "Replace from JSON with a document with no collab/docId keys",
        "U3",
    )?;
    for _ in 0..6 {
        eval(&mut page, "window.bento.undo() || ''")?;
    }
    let (u_collab, u_doc_id, _) = state(&mut page)?;
    check(
        &mut results,
        sans_sync(&u_collab) == sans_sync(&live_collab) && u_doc_id == DOCID,
        "after six undos the deck still has its own session",
    );
    let ser2 = eval(&mut page, "window.bento.serialize()")?;
    check(
        &mut results,
        carried(&secrets, &ser2).contains(&"roomKey".to_string())
            && carried(&secrets, &ser2).contains(&"ownerPriv".to_string()),
        "and the saved file still carries its keys (the round-trip orphaned nothing)",
    );

    println!("\nsync.share()");
    let share = eval(&mut page, "JSON.stringify(window.bento.sync.share())")?;
    none(&mut results, &secrets, "sync.share() return value", &share);
    let sh: Value = serde_json::from_str(&share).map_err(invalid)?;
    check(
        &mut results,
        sh["started"].is_boolean()
            && sh["online"].is_string()
            && sh.get("key").is_none()
            && sh.get("room").is_none(),
        format!("sync.share() returns status only ({share})"),
    );
    let errors = page.take_events();
    check(
        &mut results,
        !errors
            .iter()
            .any(|e| e["method"] == "Runtime.exceptionThrown"),
        "no page errors",
    );
    let sockets = eval(
        &mut page,
        "JSON.stringify(window.__nativeBlockedWebSockets)",
    )?;
    println!("\nWebSockets attempted (blocked by the offline native check): {sockets}");
    let socket_list: Vec<String> = serde_json::from_str(&sockets).map_err(invalid)?;
    check(
        &mut results,
        socket_list
            .iter()
            .all(|url| url.starts_with("ws://127.0.0.1:1/d/")),
        format!("no WebSocket left the local fixture room ({socket_list:?})"),
    );

    let _ = fs::remove_dir_all(&scratch);
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    println!("\n{passed}/{} checks passed", results.len());
    if machine {
        println!(
            "{}",
            json!({"command":"test-slides-agent-reads-browser","passed":passed,"checks":results.len(),"failures":results.len()-passed})
        );
    }
    if passed != results.len() {
        return Err(invalid("slides agent reads browser checks failed"));
    }
    Ok(())
}
